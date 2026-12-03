use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::apply_java4shell_mitigation_to_command;
use sfm_core::cancellation::CancellationToken;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;
use tokio::process::Command;
use tokio::runtime::Builder;
use tokio::time::sleep;
use tokio::time::timeout;

pub(super) fn run_fixture<T>(
    token: &CancellationToken,
    operation: impl Future<Output = Result<T>>,
) -> Result<T> {
    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            tokio::select! {
                result = operation => result,
                error = async {
                    loop {
                        token.bail_if_cancelled()?;
                        sleep(Duration::from_millis(100)).await;
                    }
                } => error,
            }
        })
}

pub(super) fn jdk_tool(home: &Path, name: &str) -> Command {
    Command::new(
        home.join("bin")
            .join(format!("{name}{}", env::consts::EXE_SUFFIX)),
    )
}

pub(super) fn java_runtime(home: &Path, host: &MinecraftToolchainEnvironment) -> Command {
    let mut command = jdk_tool(home, "java");
    apply_java4shell_mitigation_to_command(command.as_std_mut(), &[], Some(host));
    command
}

pub(super) async fn headless_contract(
    home: &Path,
    host: &MinecraftToolchainEnvironment,
    sources: impl IntoIterator<Item = PathBuf>,
    main_class: &str,
    fixture: &[u8],
) -> Result<String> {
    let temp = tempfile::tempdir()?;
    let class_name = main_class.rsplit('.').next().unwrap_or(main_class);
    let source = temp.path().join(format!("{class_name}.java"));
    fs::write(&source, fixture)?;
    execute(
        jdk_tool(home, "javac")
            .args(["--release", "17", "-proc:none", "-d"])
            .arg(temp.path())
            .args(
                sources
                    .into_iter()
                    .map(|path| dunce::simplified(&path).to_owned()),
            )
            .arg(source),
        60,
    )
    .await?;
    let result = execute(
        java_runtime(home, host)
            .arg("-cp")
            .arg(temp.path())
            .arg(main_class),
        20,
    )
    .await?;
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}

#[tracing::instrument(level = "debug", skip_all, fields(program = ?command.as_std().get_program()))]
pub(super) async fn execute(command: &mut Command, seconds: u64) -> Result<Output> {
    let output = timeout(
        Duration::from_secs(seconds),
        command.kill_on_drop(true).output(),
    )
    .await
    .wrap_err_with(|| {
        format!(
            "{} exceeded {seconds}s",
            command.as_std().get_program().to_string_lossy()
        )
    })?
    .wrap_err_with(|| {
        format!(
            "starting {}",
            command.as_std().get_program().to_string_lossy()
        )
    })?;
    ensure!(
        output.status.success(),
        "{:?} exited {}\n{}\n{}",
        command.as_std().get_program(),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output)
}
