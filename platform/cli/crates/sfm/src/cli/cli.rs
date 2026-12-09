use crate::cli::InvocationHomes;
use crate::cli::control::ActionArgs;
use crate::cli::control::ExplorerArgs;
use crate::cli::control::InstanceArgs;
use crate::cli::control::InvokeArgs;
use crate::cli::control::LogsArgs;
use crate::cli::control::ManagerArgs;
use crate::cli::control::PacketArgs;
use crate::cli::control::SpatialArgs;
use crate::cli::control::TerminalArgs;
use crate::cli::curseforge::CurseforgeArgs;
use crate::cli::curseforge::CurseforgeCommand;
use crate::cli::github::GithubArgs;
use crate::cli::github::GithubCommand;
use crate::cli::global_args::GlobalArgs;
use crate::cli::jar::JarArgs;
use crate::cli::jar::JarCommand;
use crate::cli::legacy_release_admission::LegacyReleaseAdmission;
use crate::cli::modrinth::ModrinthArgs;
use crate::cli::modrinth::ModrinthCommand;
use crate::cli::output::CliOutput;
use crate::cli::record::RecordArgs;
use crate::logging::LoggingConfig;
use facet::Facet;
use figue::FigueBuiltins;
use figue::{self as args};
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;
use std::path::Path;
use tokio::runtime::Builder as RuntimeBuilder;

/// Build, verify, and review SFM Minecraft projections.
#[derive(Facet, Debug)]
pub struct Cli {
    /// Global arguments that apply to all commands.
    #[facet(flatten)]
    pub global_args: GlobalArgs,

    /// Subcommand to run
    #[facet(args::subcommand)]
    pub command: Command,

    /// Built-in flags (--help, --version, --completions)
    #[facet(flatten)]
    pub builtins: FigueBuiltins,
}

impl Cli {
    /// # Errors
    ///
    /// This function will return an error if the log filter string is invalid.
    pub fn logging_config(
        &self,
        invocation_dir: &InvocationDirectory<'_>,
        homes: &InvocationHomes,
    ) -> eyre::Result<LoggingConfig> {
        self.global_args.logging_config(invocation_dir, homes)
    }

    /// Invoke with an explicit base directory for relative command arguments.
    /// This is the production seam used by scenario tests; it does not mutate
    /// process-wide current-directory state.
    ///
    /// # Errors
    ///
    /// Returns an error when the selected command or invocation-directory
    /// resolution fails.
    pub fn invoke_in(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        self.command
            .invoke_in(cancellation_token, invocation_dir, homes)
    }
}

/// Available commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum Command {
    /// Audit tracked Rust and Java source policy violations.
    Audit(super::audit::AuditArgs),
    /// Contributor tooling for the Rust CLI.
    Dev(super::dev::DevArgs),
    /// Legacy name for the validation matrix.
    CheckEverything(super::check_everything::CheckEverythingArgs),
    /// Synchronize selected generated projections.
    Sync(super::check_everything::CheckEverythingArgs),
    /// Incrementally compile and package selected projections.
    Build(super::check_everything::CheckEverythingArgs),
    /// Run selected validation stages across catalog projections and record their results.
    Matrix(super::check_everything::CheckEverythingArgs),
    /// Client instance tracking and management commands
    Client(super::client::ClientArgs),
    /// Build Linux container images from verified inputs.
    Container(super::container::ContainerArgs),
    /// Server instance tracking and management commands
    Server(super::server::ServerArgs),
    /// Legacy GitHub releases; catalog preparation uses `source release plan`.
    Github(super::github::GithubArgs),
    /// Home directory related commands
    Home(super::home::HomeArgs),
    /// Cache directory related commands
    Cache(super::cache::CacheArgs),
    /// `CurseForge` release and file related commands
    Curseforge(super::curseforge::CurseforgeArgs),
    /// Dependency lockfile maintenance commands
    Dependency(super::dependency::DependencyArgs),
    /// JDK discovery and selection commands
    Jdk(super::jdk::JdkArgs),
    /// Prism loader metadata commands
    Loader(super::loader::LoaderArgs),
    /// Legacy Modrinth releases; catalog preparation uses `source release plan`.
    Modrinth(super::modrinth::ModrinthArgs),
    /// Jar directory and release artifact related commands
    Jar(super::jar::JarArgs),
    /// Build and launch catalog projections with their native loader
    Run(super::run::RunArgs),
    /// Discover and run SFM `GameTests`
    GameTest(super::game_test::GameTestArgs),
    /// Discover and run SFM game-puppet definitions
    Puppet(super::puppet::PuppetArgs),
    /// Record live windows to video files with native Windows Graphics Capture
    Record(RecordArgs),
    /// Discover and run Java `JUnit` tests
    Test(super::test::TestArgs),
    /// Inspect Java tests, game tests, or puppets in a generated project.
    ProjectCatalog(super::project_catalog::ProjectCatalogArgs),
    /// Navigate and refactor Java symbols.
    Symbol(super::symbol::SymbolArgs),
    /// Compute streaming file hashes without an external hashing tool.
    Hash(super::hash::HashArgs),
    /// Highlight exact source text or run the reusable syntax worker.
    Syntax(super::syntax::SyntaxArgs),
    /// Project version- and feature-specific Minecraft sources.
    Source(super::source::SourceArgs),
    /// Inspect portable, resumable release-review sessions.
    Review(super::review::ReviewArgs),
    /// Repo root related commands
    RepoRoot(super::repo_root::RepoRootArgs),
    /// Discover and inspect live SFM Minecraft instances.
    Instance(InstanceArgs),
    /// Query and mutate generic explorer sessions in a selected game.
    Explorer(ExplorerArgs),
    /// Observe and send bounded packet values in a private integrated world.
    Packet(PacketArgs),
    /// Run spatial analysis and coverage operations in a selected game.
    Spatial(SpatialArgs),
    /// Invoke one registered SFM client action in a selected game.
    Invoke(InvokeArgs),
    /// Use the canonical action command family.
    Action(ActionArgs),
    /// Read recent Java SFM log records from a selected game.
    Logs(LogsArgs),
    /// Read an exact manager through the operator-authorized server query.
    Manager(ManagerArgs),
    /// Run a bounded structured terminal worker without opening a window.
    Terminal(TerminalArgs),
}

impl Command {
    /// Invoke with an explicit base directory for relative command arguments.
    ///
    /// # Errors
    ///
    /// Returns an error when the selected command fails.
    pub fn invoke_in(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<CliOutput> {
        let _legacy_release_admission = if self.requires_legacy_release_admission() {
            Some(LegacyReleaseAdmission::new(
                invocation_dir,
                homes.app_home(),
            )?)
        } else {
            None
        };
        let result = match self {
            Command::Instance(args) => invoke_control(args.invoke()),
            Command::Explorer(args) => invoke_control(args.invoke()),
            Command::Packet(args) => invoke_control(args.invoke()),
            Command::Spatial(args) => invoke_control(args.invoke()),
            Command::Invoke(args) => invoke_control(args.invoke()),
            Command::Action(args) => invoke_control(args.invoke()),
            Command::Logs(args) => invoke_control(args.invoke()),
            Command::Manager(args) => invoke_control(args.invoke()),
            Command::Terminal(args) => invoke_control(async { args.invoke() }),
            Command::Audit(args) => legacy_output(args.invoke_in(invocation_dir, homes.app_home())),
            Command::Dev(args) => {
                args.invoke(invocation_dir, homes.app_home(), &cancellation_token)
            }
            Command::CheckEverything(args) | Command::Matrix(args) => {
                args.invoke_in(&cancellation_token, invocation_dir, homes)
            }
            Command::Sync(args) => args.invoke_sync_in(&cancellation_token, invocation_dir, homes),
            Command::Build(args) => {
                args.invoke_build_in(&cancellation_token, invocation_dir, homes)
            }
            Command::Client(args) => legacy_output(args.invoke(invocation_dir, homes)),
            Command::Container(args) => args.invoke_in(&cancellation_token, invocation_dir, homes),
            Command::Server(args) => legacy_output(args.invoke(
                homes.host(),
                invocation_dir,
                homes.app_home(),
                homes.search_path(),
            )),
            Command::Github(args) => {
                legacy_output(args.invoke(homes.app_home(), homes.github_notes_directory()?))
            }
            Command::Home(args) => legacy_output(args.invoke(homes.app_home())),
            Command::Cache(args) => legacy_output(args.invoke_in(
                &InvocationDirectory::new(invocation_dir)?,
                homes,
                &cancellation_token,
            )),
            Command::Curseforge(args) => legacy_output(args.invoke(homes)),
            Command::Dependency(args) => {
                legacy_output(args.invoke(cancellation_token, invocation_dir, homes))
            }
            Command::Jdk(args) => args.invoke_in(
                &cancellation_token,
                &InvocationDirectory::new(invocation_dir)?,
                homes,
            ),
            Command::Loader(args) => legacy_output(args.invoke(
                homes.host(),
                invocation_dir,
                homes.app_home(),
                homes.cache_home()?,
            )),
            Command::Modrinth(args) => legacy_output(args.invoke(homes.app_home())),
            Command::Jar(args) => {
                legacy_output(args.invoke(cancellation_token, invocation_dir, homes))
            }
            Command::Run(args) => {
                legacy_output(args.invoke(cancellation_token, invocation_dir, homes))
            }
            Command::GameTest(args) => {
                legacy_output(args.invoke(cancellation_token, invocation_dir, homes))
            }
            Command::Puppet(args) => {
                legacy_output(args.invoke(cancellation_token, invocation_dir, homes))
            }
            Command::Record(args) => args.invoke(&cancellation_token, invocation_dir),
            Command::Test(args) => args.invoke(cancellation_token, invocation_dir, homes),
            Command::ProjectCatalog(args) => {
                legacy_output(args.invoke(cancellation_token, invocation_dir))
            }
            Command::Symbol(args) => args.invoke_in(&cancellation_token, invocation_dir, homes),
            Command::Hash(args) => args.invoke_in(&cancellation_token, invocation_dir),
            Command::Syntax(args) => args.invoke(&cancellation_token, invocation_dir),
            Command::Source(args) => args.invoke_in(&cancellation_token, invocation_dir, homes),
            Command::Review(args) => {
                args.invoke_with_cancellation(invocation_dir, &cancellation_token)
            }
            Command::RepoRoot(args) => legacy_output(
                args.invoke_in(&InvocationDirectory::new(invocation_dir)?, homes.app_home()),
            ),
        };
        result.map_err(|error| homes.explain_cache_error(error))
    }

    fn requires_legacy_release_admission(&self) -> bool {
        match self {
            Command::Github(GithubArgs {
                command: GithubCommand::Release(_),
            })
            | Command::Curseforge(CurseforgeArgs {
                command: CurseforgeCommand::Release(_),
            })
            | Command::Modrinth(ModrinthArgs {
                command: ModrinthCommand::Release(_),
            }) => true,
            Command::Jar(JarArgs {
                command: JarCommand::Collect(args),
            }) => args.projection.is_none(),
            _ => false,
        }
    }
}

fn legacy_output(result: eyre::Result<()>) -> eyre::Result<CliOutput> {
    result?;
    Ok(CliOutput::none())
}

fn invoke_control(
    command: impl Future<Output = eyre::Result<CliOutput>>,
) -> eyre::Result<CliOutput> {
    let runtime = RuntimeBuilder::new_multi_thread().enable_all().build()?;
    runtime.block_on(Box::pin(command))
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use super::Command;
    use crate::cli::jar::JarArgs;
    use crate::cli::jar::JarBuildOptionsArgs;
    use crate::cli::jar::JarCommand;
    use gix::init as init_repository;
    use sfm_build::jar_build::BuildSelection;
    use sfm_build::jar_build::ClientPuppetKeepOpen;
    use sfm_build::jar_build::Parallelism;
    use sfm_core::paths::AppHome;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use sfm_projection::sfm_repo_path::SfmRepoPath;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn jar_build_discovers_projection_from_a_nested_invocation() -> eyre::Result<()> {
        let checkout = tempdir()?;
        init_repository(checkout.path())?;
        let projection = "sfm-dev/mc-1.19.2";
        write_project_catalog_fixture(checkout.path(), projection, "1.19.2")?;
        let invocation_dir = checkout.path().join("platform/minecraft");
        let cli = figue::from_slice::<Cli>(&[
            "jar",
            "build",
            "--projection",
            "sfm-dev/*",
            "--artifact-source",
            "local-maven",
        ])
        .into_result()?
        .get_silent();
        let Command::Jar(JarArgs {
            command: JarCommand::Build(command),
        }) = cli.command
        else {
            panic!("expected jar build command");
        };
        let app_home = AppHome(checkout.path().join("app-home"));
        let options = command.into_request(&app_home, &invocation_dir)?;
        let BuildSelection::Projection {
            repo_root,
            projections,
        } = options.project.targets.selection
        else {
            panic!("expected projection build targets");
        };
        assert_eq!(repo_root, SfmRepoPath::try_from(checkout.path())?);
        assert!(matches!(projections.as_slice(), [name] if name.as_str() == projection));
        assert_eq!(
            options.project.build.artifacts.artifact_sources,
            [invocation_dir.join("local-maven")]
        );
        Ok(())
    }

    #[test]
    fn zero_parallelism_fails_before_checkout_discovery() -> eyre::Result<()> {
        let args = figue::from_slice::<JarBuildOptionsArgs>(&[
            "--projection",
            "sfm-dev/mc-1.19.2",
            "--parallel",
            "0",
        ])
        .into_result()?
        .get_silent();
        let invocation_dir = Path::new(if cfg!(windows) {
            "C:/fixture-invocation-directory"
        } else {
            "/fixture-invocation-directory"
        });
        let app_home = AppHome(invocation_dir.join("app-home"));
        let error = args
            .into_project_request(&app_home, invocation_dir)
            .expect_err("zero parallelism should fail before checking the fixture path");
        assert_eq!(error.to_string(), "--parallel must be greater than zero");
        Ok(())
    }

    #[test]
    fn bare_parallelism_uses_the_default_worker_limit() -> eyre::Result<()> {
        assert_eq!(Parallelism::from_cli(None)?, Parallelism::Sequential);
        assert_eq!(
            Parallelism::from_cli(Some(None))?,
            Parallelism::Parallel {
                limit: Parallelism::DEFAULT_LIMIT
            }
        );
        Ok(())
    }

    #[test]
    fn client_puppet_keep_open_supports_durations_and_indefinite_waits() -> eyre::Result<()> {
        assert_eq!(
            ClientPuppetKeepOpen::from_cli(Some(None))?,
            ClientPuppetKeepOpen::Forever
        );
        for (duration, seconds) in [("5m", 300), ("90", 90)] {
            assert_eq!(
                ClientPuppetKeepOpen::from_cli(Some(Some(duration.to_owned())))?,
                ClientPuppetKeepOpen::Countdown { seconds }
            );
        }
        Ok(())
    }
}
