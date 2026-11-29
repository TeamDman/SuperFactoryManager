use crate::cancellation::CancellationToken;
use crate::source_projection::provenance::sha256;
use crate::source_projection::sync::MANIFEST_FILE;
use crate::terminal_output::stdout_line;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command as ProcessCommand;
use std::thread;
use std::time::Duration;

pub(super) fn validate_gradle_task(task: &str) -> Result<()> {
    let name = task.strip_prefix(':').unwrap_or(task);
    ensure!(
        !name.is_empty()
            && name.split(':').all(|segment| {
                segment
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                    && segment
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            }),
        "Gradle task must be one task path containing only letters, digits, '_', '-' and ':'"
    );
    Ok(())
}

pub(super) fn validate_gradle_profile(profile: &str) -> Result<()> {
    ensure!(
        !profile.is_empty()
            && profile.len() <= 64
            && profile.as_bytes()[0].is_ascii_alphanumeric()
            && profile
                .bytes()
                .all(|byte| { byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') }),
        "Gradle profile must be a nonempty ID of at most 64 letters, digits, '_', '-' or '.'"
    );
    Ok(())
}

pub(super) fn game_test_exit_override(
    repo_root: &Path,
    target: &str,
    task: &str,
) -> Option<PathBuf> {
    (task == "runGameTestServer" && matches!(target, "1.19.2" | "1.19.4")).then(|| {
        repo_root.join(
            "platform/cli/sfm-propagate-changes/gradle/forge-game-test-no-force-exit.init.gradle",
        )
    })
}

pub(super) struct GradleRunOptions<'a> {
    pub(super) profile: Option<&'a str>,
    pub(super) offline: bool,
    pub(super) init_script: Option<&'a Path>,
}

pub(super) fn run_project_gradle(
    project_root: &Path,
    task: &str,
    development_version: &str,
    java_home: &Path,
    options: &GradleRunOptions<'_>,
    cancellation: &CancellationToken,
) -> Result<()> {
    let wrapper = project_root.join(if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    });
    ensure!(wrapper.is_file(), "projected Gradle wrapper is missing");
    let mut command = ProcessCommand::new(&wrapper);
    command
        .current_dir(project_root)
        .arg("--no-daemon")
        .arg(format!("-Pmod_version={development_version}"));
    if options.offline {
        command.arg("--offline");
    }
    if let Some(profile) = options.profile {
        command.arg(format!("-PsfmProfile={profile}"));
    }
    if let Some(script) = options.init_script {
        ensure!(script.is_file(), "GameTest Gradle init script is missing");
        // Windows fs::canonicalize yields a \\?\ path that cmd.exe splits when it
        // launches gradlew.bat. Gradle then sees only a stray backslash as the script.
        let script =
            dunce::canonicalize(script).wrap_err("cannot resolve GameTest Gradle init script")?;
        command.arg("--init-script").arg(script);
    }
    let mut child = command
        .arg(task)
        .env("JAVA_HOME", java_home)
        .spawn()
        .wrap_err_with(|| format!("cannot start projected Gradle task '{task}'"))?;
    loop {
        if let Some(status) = child
            .try_wait()
            .wrap_err("cannot wait for projected Gradle")?
        {
            ensure!(
                status.success(),
                "projected Gradle task '{task}' failed with status {status}; project retained at '{}'",
                project_root.display()
            );
            return Ok(());
        }
        if cancellation.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            eyre::bail!(
                "projected Gradle task '{task}' was cancelled; project retained at '{}'",
                project_root.display()
            );
        }
        thread::sleep(Duration::from_millis(200));
    }
}

pub(super) fn development_mod_version(project_root: &Path) -> Result<String> {
    let base = gradle_property(project_root, "mod_version")?;
    ensure!(
        base.len() <= 64
            && base
                .bytes()
                .all(|byte| { byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-') }),
        "projected mod_version is not safe to use in a development artifact name"
    );
    let provenance = fs::read(project_root.join(MANIFEST_FILE))
        .wrap_err("cannot read projected provenance for development version")?;
    let digest = sha256(&provenance);
    let short = digest
        .strip_prefix("sha256:")
        .and_then(|hex| hex.get(..12))
        .ok_or_else(|| eyre::eyre!("invalid projected provenance digest"))?;
    Ok(format!("{base}-dev.{short}"))
}

pub(super) fn gradle_property(project_root: &Path, name: &str) -> Result<String> {
    let properties = fs::read_to_string(project_root.join("gradle.properties"))
        .wrap_err("cannot read projected gradle.properties")?;
    let values = properties
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') || line.starts_with('!') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            (key.trim() == name).then(|| value.trim())
        })
        .collect::<Vec<_>>();
    ensure!(
        values.len() == 1 && !values[0].is_empty(),
        "projected gradle.properties needs exactly one nonempty '{name}'"
    );
    Ok(values[0].to_owned())
}

pub(super) fn report_build_artifacts(project_root: &Path, task: &str, version: &str) -> Result<()> {
    let libs = project_root.join("build/libs");
    let name = gradle_property(project_root, "mod_name")?;
    let minecraft = gradle_property(project_root, "minecraft_version")?;
    let prefix = format!("{name}-MC{minecraft}-{version}");
    let mut jars = if libs.is_dir() {
        fs::read_dir(&libs)?
            .map(|entry| {
                let entry = entry?;
                let path = entry.path();
                let file_name = entry.file_name();
                let file_name = file_name.to_string_lossy();
                let matches = (file_name == format!("{prefix}.jar")
                    || file_name.starts_with(&format!("{prefix}-")) && file_name.ends_with(".jar"))
                    && !file_name.ends_with("-sources.jar")
                    && !file_name.ends_with("-javadoc.jar")
                    && path.is_file();
                Ok(matches.then_some(path))
            })
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    jars.sort();
    if !jars.is_empty() {
        for jar in jars {
            stdout_line(format!("built JAR: {}", jar.display()))?;
        }
    } else if task == "jar" {
        eyre::bail!(
            "projected jar task succeeded but no non-source JAR for '{prefix}' exists under '{}'",
            libs.display()
        );
    } else {
        stdout_line(format!("build outputs retained under {}", libs.display()))?;
    }
    Ok(())
}
