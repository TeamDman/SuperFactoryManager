use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::cli::test::java_fixture::execute;
use crate::cli::test::java_fixture::java_runtime;
use crate::cli::test::java_fixture::jdk_tool;
use crate::cli::test::java_fixture::run_fixture;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::paths::AppHome;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::env::join_paths;
use std::fs::File;
use std::fs::{self};
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::sleep;
use tokio::time::timeout;

#[derive(Debug, Facet)]
pub struct VoxControlArgs {
    /// Checkout containing the synchronized 1.19.2 development projection.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Full JDK with Java 17 compilation support.
    #[facet(args::named)]
    pub java_home: PathBuf,
    /// Java runtime JAR for the generated Vox bindings.
    #[facet(args::named)]
    pub runtime_jar: PathBuf,
    /// Rust sfm control CLI executable from this checkout.
    #[facet(args::named)]
    pub sfm: PathBuf,
    /// New directory for fixture logs and compiled Java classes.
    #[facet(args::named)]
    pub output: PathBuf,
}

#[derive(Facet)]
struct InstanceList {
    live_count: usize,
    descriptor_dir: String,
    instances: Vec<InstanceStatus>,
}

#[derive(Facet)]
struct InstanceStatus {
    instance_id: String,
    minecraft_version: String,
    health: String,
    detail: String,
}

#[derive(Facet)]
struct Echo {
    instance_id: String,
    canonical_action: String,
    feedback: Vec<String>,
}

impl VoxControlArgs {
    pub(in crate::cli::test) fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        token: &CancellationToken,
        host: &MinecraftToolchainEnvironment,
    ) -> Result<CliOutput> {
        let root = SfmRepoPath::discover_for_app_home(
            self.repo_root.as_deref(),
            invocation_dir,
            app_home,
        )?;
        let out = invocation_dir.join(self.output);
        fs::create_dir(&out)
            .wrap_err_with(|| format!("creating fresh output directory {}", out.display()))?;
        let classes = out.join("classes");
        fs::create_dir(&classes)?;
        let jar = invocation_dir.join(self.runtime_jar);
        let sfm = invocation_dir.join(self.sfm);
        let home = invocation_dir.join(self.java_home);
        let server_java = out.join("ControlServer.java");
        fs::write(
            &server_java,
            include_bytes!("../../../../tests/fixtures/vox-control/ControlServer.java"),
        )?;
        let generated = root.join("platform/minecraft/projections/sfm-dev/mc-1.19.2/src/main/java/ca/teamdman/sfm/client/control/generated");
        let mut sources = fs::read_dir(generated)?
            .map(|entry| Ok(entry?.path()))
            .collect::<io::Result<Vec<_>>>()?;
        sources.retain(|p| p.extension().is_some_and(|ext| ext == "java"));
        sources.sort();
        ensure!(!sources.is_empty(), "generated control sources are missing");
        run_fixture(token, async {
            execute(
                jdk_tool(&home, "javac")
                    .args(["--release", "17", "-Xlint:all", "-Werror", "-cp"])
                    .arg(&jar)
                    .arg("-d")
                    .arg(&classes)
                    .args(sources.iter().map(|path| dunce::simplified(path)))
                    .arg(server_java),
                60,
            )
            .await?;
            let log = File::create(out.join("server.log"))?;
            let live = out.join("live");
            let mut server = java_runtime(&home, host)
                .args(["-ea", "-cp"])
                .arg(join_paths([&classes, &jar])?)
                .arg("ControlServer")
                .arg(live.join("fixture.json"))
                .stdout(log.try_clone()?)
                .stderr(log)
                .kill_on_drop(true)
                .spawn()?;
            let result = async {
                timeout(Duration::from_secs(10), async {
                    while !live.join("ready").try_exists()? {
                        ensure!(
                            server.try_wait()?.is_none(),
                            "Java fixture exited before readiness, see server.log"
                        );
                        sleep(Duration::from_millis(30)).await;
                    }
                    Ok::<_, eyre::Report>(())
                })
                .await
                .wrap_err("Java fixture did not become ready, see server.log")??;
                check_wire(&sfm, &out).await
            }
            .await;
            if server.try_wait()?.is_none() {
                server.kill().await?;
            }
            result
        })
    }
}

async fn invoke(sfm: &Path, out: &Path, label: &str, mode: &str, args: &[&str]) -> Result<Vec<u8>> {
    let output = execute(
        Command::new(sfm)
            .args(["--output-format", "json"])
            .args(args)
            .arg("--descriptor-dir")
            .arg(out.join(mode)),
        20,
    )
    .await?;
    fs::write(out.join(format!("{label}.stdout")), &output.stdout)?;
    fs::write(out.join(format!("{label}.stderr")), output.stderr)?;
    Ok(output.stdout)
}

async fn check_wire(sfm: &Path, out: &Path) -> Result<CliOutput> {
    const ID: &str = "sfm-wire-fixture";
    const MESSAGE: &str = "cutover-π-世界";
    let list = ["instance", "list"];
    for (mode, label) in [
        ("live", "discover"),
        ("bad-auth", "reject-auth"),
        ("bad-protocol", "reject-protocol"),
    ] {
        let bytes = invoke(sfm, out, label, mode, &list).await?;
        let result: InstanceList = facet_json::from_slice(&bytes)?;
        ensure!(
            Path::new(&result.descriptor_dir) == out.join(mode),
            "sfm discovery used another descriptor directory"
        );
        let [fixture] = result.instances.as_slice() else {
            eyre::bail!("{label} expected exactly one fixture instance");
        };
        let valid = match mode {
            "live" => {
                result.live_count == 1
                    && fixture.health == "live"
                    && fixture.instance_id == ID
                    && fixture.minecraft_version == "not-minecraft"
            }
            "bad-auth" => result.live_count == 0 && fixture.detail.contains("AuthenticationFailed"),
            _ => {
                result.live_count == 0
                    && (fixture.health == "incompatible"
                        || fixture.detail.contains("ProtocolMismatch"))
            }
        };
        ensure!(valid, "{label} failed: {}", String::from_utf8_lossy(&bytes));
    }
    let bytes = invoke(
        sfm,
        out,
        "echo",
        "live",
        &["action", "invoke", "sfm:echo", MESSAGE],
    )
    .await?;
    let result: Echo = facet_json::from_slice(&bytes)?;
    ensure!(
        result.instance_id == ID
            && result.canonical_action == "sfm:echo"
            && result.feedback.iter().any(|text| text == MESSAGE),
        "Unicode echo did not round-trip"
    );
    let checks = ["discover", "reject-auth", "reject-protocol", "echo"];
    fs::write(
        out.join("receipt.json"),
        facet_json::to_string_pretty(&checks)?,
    )?;
    Ok(CliOutput::facet(checks))
}
