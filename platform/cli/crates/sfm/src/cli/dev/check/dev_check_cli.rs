use crate::cancellation::CancellationToken;
use crate::cli::output::CliOutput;
use crate::paths::AppHome;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use figue as args;
use std::fs::File;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[derive(Debug, Facet)]
pub struct DevCheckArgs {
    /// SFM checkout containing the Rust CLI.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Cargo executable, by path or executable name.
    #[facet(default = PathBuf::from("cargo"), args::named)]
    pub cargo: PathBuf,
    /// Rustup executable used to run the installed nightly formatter.
    #[facet(default = PathBuf::from("rustup"), args::named)]
    pub rustup: PathBuf,
    /// Cargo output directory. Defaults to Cargo's configured target directory.
    #[facet(default, args::named)]
    pub target_dir: Option<PathBuf>,
    /// Maximum parallel Cargo jobs and Rust test threads in a stage.
    #[facet(default = 2, args::named)]
    pub jobs: usize,
    /// Maximum runtime for each tool invocation in seconds.
    #[facet(default = 300, args::named)]
    pub timeout_secs: u64,
}

#[derive(Facet)]
struct CargoMetadata {
    packages: Vec<Package>,
}

#[derive(Facet)]
struct Package {
    name: String,
    dependencies: Vec<Dependency>,
}

#[derive(Facet)]
struct Dependency {
    name: String,
    rename: Option<String>,
}

fn check_dependencies(metadata: &str) -> Result<()> {
    let metadata: CargoMetadata = facet_json::from_str(metadata)?;
    let forbidden = metadata
        .packages
        .iter()
        .flat_map(|package| {
            package
                .dependencies
                .iter()
                .filter(|dep| matches!(dep.name.as_str(), "serde" | "serde_json"))
                .map(move |dep| {
                    let name = dep.rename.as_ref().map_or_else(
                        || dep.name.clone(),
                        |rename| format!("{} as {rename}", dep.name),
                    );
                    format!("{}: {name}", package.name)
                })
        })
        .collect::<Vec<_>>();
    ensure!(
        forbidden.is_empty(),
        "use Facet for direct serialization dependencies: {}",
        forbidden.join(", ")
    );
    Ok(())
}

#[derive(Facet)]
struct Step {
    stage: String,
    elapsed_ms: u64,
    success: bool,
    detail: String,
}

impl DevCheckArgs {
    fn commands(&self, invocation_dir: &Path, jobs: &str) -> [(&'static str, Command); 6] {
        let executable = |program: &Path| {
            if program.components().count() > 1 {
                invocation_dir.join(program)
            } else {
                program.to_owned()
            }
        };
        let cargo = executable(&self.cargo);
        let mut metadata = Command::new(&cargo);
        metadata.args([
            "metadata",
            "--no-deps",
            "--locked",
            "--offline",
            "--format-version",
            "1",
        ]);
        let mut fmt = Command::new(executable(&self.rustup));
        fmt.args(["run", "nightly", "--"])
            .arg(&cargo)
            .args(["fmt", "--all", "--check"]);
        let stage_command = |verb: &str, args: &[&str]| {
            let mut command = Command::new(&cargo);
            command
                .args([verb, "--offline", "--locked", "--jobs", jobs])
                .args(args);
            command
        };
        [
            ("dependency-policy", metadata),
            ("format", fmt),
            (
                "clippy",
                stage_command(
                    "clippy",
                    &[
                        "--workspace",
                        "--all-targets",
                        "--all-features",
                        "--",
                        "-D",
                        "warnings",
                    ],
                ),
            ),
            (
                "all-features-build",
                stage_command("build", &["--workspace", "--all-features", "--quiet"]),
            ),
            (
                "all-features-tests",
                stage_command(
                    "test",
                    &[
                        "--workspace",
                        "--all-features",
                        "--quiet",
                        "--",
                        "--test-threads",
                        jobs,
                    ],
                ),
            ),
            (
                "default-build",
                stage_command("build", &["--workspace", "--quiet"]),
            ),
        ]
    }

    pub(in crate::cli::dev) fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        cancel: &CancellationToken,
    ) -> Result<CliOutput> {
        ensure!(
            self.jobs > 0 && self.timeout_secs > 0,
            "--jobs and --timeout-secs must be positive"
        );
        let root = SfmRepoPath::discover_for_app_home(
            self.repo_root.as_deref(),
            invocation_dir,
            app_home,
        )?;
        let project = dunce::simplified(root.as_path()).join("platform/cli");
        let jobs = self.jobs.to_string();
        let mut report = Vec::new();
        for (stage, mut command) in self.commands(invocation_dir, &jobs) {
            cancel.bail_if_cancelled()?;
            command
                .current_dir(&project)
                .env("CARGO_NET_OFFLINE", "true")
                .env("RUSTUP_AUTO_INSTALL", "0");
            if let Some(target) = &self.target_dir {
                command.env("CARGO_TARGET_DIR", invocation_dir.join(target));
            }
            let _span = tracing::info_span!("dev_check_stage", stage).entered();
            let start = Instant::now();
            let result = run_stage(
                &mut command,
                stage,
                Duration::from_secs(self.timeout_secs),
                cancel,
            );
            let elapsed_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            let success = result.is_ok();
            let detail = result
                .err()
                .map_or_else(String::new, |error| format!("{error:#}"));
            tracing::info!(
                stage,
                elapsed_ms,
                success,
                detail,
                "contributor check finished"
            );
            report.push(Step {
                stage: stage.to_owned(),
                elapsed_ms,
                success,
                detail,
            });
            if !success {
                return Ok(CliOutput::facet_with_status(report, 1));
            }
        }
        Ok(CliOutput::facet(report))
    }
}

fn run_stage(
    command: &mut Command,
    stage: &str,
    limit: Duration,
    cancel: &CancellationToken,
) -> Result<()> {
    let mut stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    let mut child = command.spawn()?;
    #[cfg(windows)]
    let job = super::stage_job::attach(&mut child)?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.is_cancelled() || start.elapsed() >= limit {
            #[cfg(windows)]
            drop(job);
            #[cfg(unix)]
            {
                use rustix::process::Pid;
                use rustix::process::Signal;
                use rustix::process::kill_process_group;
                kill_process_group(Pid::from_child(&child), Signal::KILL)?;
            }
            #[cfg(not(any(windows, unix)))]
            child.kill()?;
            child.wait()?;
            cancel.bail_if_cancelled()?;
            eyre::bail!("{stage} exceeded {} seconds", limit.as_secs());
        }
        thread::sleep(Duration::from_millis(50));
    };
    if !status.success() {
        eyre::bail!(
            "{stage} exited {status}\n{}\n{}",
            diagnostic_tail(stdout)?,
            diagnostic_tail(stderr)?
        );
    }
    if stage == "dependency-policy" {
        stdout.rewind()?;
        let mut metadata = String::new();
        stdout
            .read_to_string(&mut metadata)
            .wrap_err("reading Cargo metadata")?;
        check_dependencies(&metadata)?;
    }
    Ok(())
}

fn diagnostic_tail(mut file: File) -> Result<String> {
    let offset = file.metadata()?.len().saturating_sub(16 * 1024);
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_policy_checks_original_package_name_across_aliases() {
        let good = r#"{"packages":[{"name":"sfm","dependencies":[]},{"name":"sfm-build","dependencies":[{"name":"teamy-facet","rename":"facet"}]}]}"#;
        check_dependencies(good).unwrap();
        let denied = good.replace("teamy-facet", "serde_json");
        assert!(
            check_dependencies(&denied)
                .unwrap_err()
                .to_string()
                .contains("serde_json as facet")
        );
    }
}
