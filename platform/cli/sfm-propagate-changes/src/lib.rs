use crate::jar_build::MinecraftToolchainEnvironment;
use std::env;
use std::process::ExitCode;
#[cfg(windows)]
use teamy_windows::console;
#[cfg(windows)]
use teamy_windows::string;
pub mod artifact_lock;
pub mod branch_targets;
pub mod cancellation;
pub mod cli;
pub mod colour;
pub mod container_build;
pub mod curseforge;
pub(crate) mod duration_watchdog;
pub(crate) mod dependency_classfile_stubs;
pub(crate) mod dependency_inventory;
pub(crate) mod dependency_locked_sources;
pub(crate) mod dependency_sources;
mod file_identity;
#[cfg(test)]
pub(crate) mod git_fixture;
pub(crate) mod git_read;
pub mod github_issue_tracker_url;
pub mod github_username;
pub mod gradle_dot_properties_file_content;
pub mod gradle_properties_key;
pub mod gradle_properties_value;
pub mod gradle_properties_version_edit;
pub mod jar_build;
pub mod java_analysis;
pub mod java_identifier;
pub mod java_package_name;
pub(crate) mod java_source_catalog;
pub mod jdk;
pub(crate) mod jdk_artifact_cache;
pub(crate) mod jdk_install_control;
pub mod jdk_preferences;
pub mod logging;
pub mod minecraft_date_version_pair_proxy;
pub mod minecraft_mapping_version;
pub mod minecraft_mapping_version_proxy;
pub mod mod_authors;
pub mod mod_authors_csv_proxy;
pub mod mod_description;
pub mod mod_group_id;
pub mod mod_id;
pub mod mod_issue_tracker;
pub mod mod_name;
pub mod mod_software_license;
pub mod mod_version;
pub mod modrinth;
pub mod one_password;
pub mod panic;
pub mod paths;
pub(crate) mod payload_fetcher;
pub mod prism;
pub mod raw_gradle_properties_document;
pub mod release_report;
pub mod release_review_capture;
mod release_review_capture_io;
pub mod release_review_git;
pub mod release_review_java_diff;
pub mod release_review_ledger;
pub mod release_review_ledger_resolve;
pub mod release_review_materialize;
pub mod release_review_source_probe;
pub mod release_review_surface_v1;
pub mod release_review_text_diff;
pub mod release_review_v1;
pub mod release_review_working_tree;
pub mod release_review_working_tree_materialize;
pub mod review_session_v1;
pub mod review_session_v2;
pub mod semver_version_bound;
pub mod semver_version_range;
pub mod sfm_gradle_dot_properties_file_content;
pub mod sfm_mod_authors;
pub mod sfm_mod_description;
pub mod sfm_mod_group_id;
pub mod sfm_mod_id;
pub mod sfm_mod_issue_tracker;
pub mod sfm_mod_name;
pub mod sfm_mod_software_license;
pub mod sfm_mod_version;
pub mod sfm_path;
pub(crate) mod sfm_template;
pub mod software_license;
pub mod software_license_declaration;
pub mod source_archive;
pub mod source_audit;
pub mod source_cache;
pub mod source_comparison;

pub(crate) mod source_decompile;
pub mod source_git;
pub(crate) mod source_maven;
pub mod source_projection;
pub(crate) mod source_provider;
mod startup_argv;
pub mod syntax_highlight;
pub mod terminal_output;
pub mod toolchain_lockfile_schema;
pub(crate) mod toolchain_lockfile_write;
pub mod worktree;

// Allocator policy belongs to each executable. In particular, enabling a
// diagnostic feature on this library must not instrument every allocation in
// downstream integration-test executables. Unit tests use the application's
// normal allocator, including its behavior under parallel allocation load.
#[cfg(test)]
#[global_allocator]
static TEST_ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use crate::cli::Cli;
use crate::paths::InvocationDirectory;
use chrono::DateTime;
use chrono::Local;
use chrono::Utc;
use std::ops::ControlFlow;

/// Version string combining package version, git revision, and build time.
fn version() -> String {
    let built_at = option_env!("BUILD_TIMESTAMP_UNIX")
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|timestamp| DateTime::<Utc>::from_timestamp(timestamp, 0))
        .map_or_else(
            || "unknown build time".to_string(),
            |timestamp| {
                timestamp
                    .with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M:%S %Z")
                    .to_string()
            },
        );

    format!(
        "{} (rev {}, built {})",
        env!("CARGO_PKG_VERSION"),
        env!("GIT_REVISION"),
        built_at,
    )
}

fn reject_stage_log_file_before_logging(cli: &Cli) -> eyre::Result<()> {
    if cli.global_args.log_file.is_some() && cli.defers_file_logging() {
        eyre::bail!("source frozen-preset-stage rejects global --log-file before logging starts");
    }
    Ok(())
}

/// Entrypoint for the program.
///
/// # Errors
///
/// This function will return an error if `color_eyre` installation, CLI parsing, logging initialization, or command execution fails.
pub fn main() -> eyre::Result<ExitCode> {
    if java_analysis::run_live_definition_worker_from_env()? {
        return Ok(ExitCode::SUCCESS);
    }
    if java_analysis::run_dependency_index_worker_from_env()? {
        return Ok(ExitCode::SUCCESS);
    }
    // Install color_eyre for better error reports
    color_eyre::install()?;
    let cancellation_token = cancellation::install_ctrlc_handler()?;

    let arguments = startup_argv::unicode_arguments(env::args_os())?;
    let parse_arguments = arguments.iter().skip(1).cloned().collect::<Vec<_>>();
    let version = version();

    // Parse command line arguments using figue.
    let parsed = figue::Driver::new(
        figue::builder::<Cli>()
            .map_err(|error| eyre::eyre!("invalid CLI schema: {error}"))?
            .cli(move |c| c.args(parse_arguments))
            .help(|h| h.version(version))
            .build(),
    )
    .run();
    let mut cli: Cli = match startup_argv::finish_parse(parsed)? {
        ControlFlow::Continue(cli) => cli,
        ControlFlow::Break(exit_code) => return Ok(exit_code),
    };

    // Candidate-only staging must not let a global log path write elsewhere
    // before the command has checked its external checkout boundary.
    reject_stage_log_file_before_logging(&cli)?;

    let cwd = env::current_dir()?;
    let invocation_dir = InvocationDirectory::new(&cwd)?;
    let platform_dirs =
        directories_next::ProjectDirs::from("", "teamdman", paths::APP_HOME_DIR_NAME);
    let app_override = env::var_os(paths::APP_HOME_ENV_VAR);
    let app_home = paths::AppHome::resolve(
        &invocation_dir,
        app_override.as_deref().map(std::path::Path::new),
        platform_dirs
            .as_ref()
            .map(directories_next::ProjectDirs::config_dir),
    )?;
    let cache_home = paths::CacheHome::resolve(
        &app_home,
        env::var_os(paths::APP_CACHE_ENV_VAR).map(std::path::PathBuf::from),
        platform_dirs
            .as_ref()
            .map(directories_next::ProjectDirs::cache_dir),
    );
    let mut host = MinecraftToolchainEnvironment::default();
    let java_trust = jar_build::java_trust::JavaTrustConfig::from_variables(
        env::vars_os().inspect(|(name, value)| host.observe(name, value)),
    );
    let temporary_directory = env::temp_dir();
    host.select_paths(invocation_dir.as_path(), temporary_directory.clone());
    let search_path = host.value("PATH").unwrap_or_default();
    let legacy_definition_pipeline = env::var_os("SFM_JAVA_DEFINITION_PIPELINE")
        .is_some_and(|value| value.eq_ignore_ascii_case("legacy"));
    let homes = cli::InvocationHomes::new_selected(app_home, cache_home)
        .with_available_parallelism(
            std::thread::available_parallelism().unwrap_or(std::num::NonZeroUsize::MIN),
        )
        .with_build_environment(host, java_trust)
        .with_executable(env::current_exe()?)
        .with_process_options(search_path, legacy_definition_pipeline);

    let discovery_inputs = |inherit: bool| {
        let key = if inherit {
            env::var_os(curseforge::CURSEFORGE_CORE_API_KEY_ENV_VAR)
        } else {
            None
        };
        curseforge::CurseforgeDiscovery::new(
            key.as_deref(),
            platform_dirs
                .as_ref()
                .map(directories_next::ProjectDirs::data_local_dir),
        )
    };
    let homes = match &mut cli.command {
        cli::Command::Container(args)
            if matches!(&args.command, cli::container::ContainerCommand::Build(_)) =>
        {
            let home = env::var_os("CARGO_HOME")
                .map(|path| invocation_dir.as_path().join(path))
                .or_else(|| {
                    directories_next::UserDirs::new().map(|dirs| dirs.home_dir().join(".cargo"))
                });
            homes.with_container_cargo_home(home)
        }
        cli::Command::Modrinth(args) => {
            args.supply_token(|| env::var_os(modrinth::MODRINTH_TOKEN_ENV_VAR));
            homes
        }
        cli::Command::Curseforge(args) => {
            homes.with_discovery(discovery_inputs(args.inherits_discovery_key()))
        }
        cli::Command::Dependency(args) => match &args.command {
            cli::dependency::DependencyCommand::Add(add) if add.curseforge_project.is_some() => {
                homes.with_discovery(discovery_inputs(add.curseforge_api_key.is_none()))
            }
            cli::dependency::DependencyCommand::Refresh(_) => {
                homes.with_discovery(discovery_inputs(true))
            }
            _ => homes,
        },
        cli::Command::Github(_) => homes.with_github_notes_directory(temporary_directory),
        _ => homes,
    };

    let mut logging = cli.logging_config(&invocation_dir, &homes)?;
    logging.environment = logging::LoggingEnvironment {
        rust_log: env::var("RUST_LOG").ok(),
        terminal_color: std::io::IsTerminal::is_terminal(&std::io::stderr())
            && env::var_os("NO_COLOR").is_none(),
        tracy_requested: env::var("SFM_ENABLE_TRACY_LAYER").is_ok_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        }),
    };
    logging::init_logging(&logging, &cancellation_token)?;
    startup_argv::log::<Cli>(&arguments)?;
    let homes = homes.with_arguments(arguments);

    #[cfg(windows)]
    {
        // Enable ANSI support on Windows
        // This fails in a pipe scenario, so we ignore the error

        let _ = console::enable_ansi_support();

        // Warn if UTF-8 is not enabled on Windows
        #[cfg(windows)]
        string::warn_if_utf8_not_enabled();
    };

    // Invoke whatever command was requested and render typed output once.
    let requested_output_format = cli.global_args.output_format;
    let output = cli
        .invoke_in(cancellation_token, invocation_dir.as_path(), &homes)
        .inspect_err(|_| {
            tracing::error!("Command failed; detailed error is written to stderr");
        })?;
    let exit_code = output.exit_code();
    output.emit(requested_output_format).inspect_err(|_| {
        tracing::error!("Command output failed; detailed error is written to stderr");
    })?;
    tracing::debug!(?exit_code, "Command completed");
    Ok(ExitCode::from(exit_code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::InvocationHomes;
    use crate::paths::AppHome;
    use crate::paths::CacheHome;
    use std::path::PathBuf;

    fn stage_cli(log_file: Option<PathBuf>) -> Cli {
        Cli {
            global_args: cli::global_args::GlobalArgs {
                log_file,
                ..Default::default()
            },
            command: cli::Command::Source(cli::source::SourceArgs {
                command: cli::source::SourceCommand::Legacy(cli::source::LegacySourceArgs {
                    command: cli::source::LegacySourceCommand::FrozenPresetStage(
                        cli::source::FrozenPresetStageArgs {
                            repo_root: PathBuf::from("authored"),
                            candidate_root: PathBuf::from("candidate"),
                            preview: PathBuf::from("preview.json"),
                            preview_sha256: "sha256:reviewed".to_owned(),
                            apply: false,
                        },
                    ),
                }),
            }),
            builtins: figue::FigueBuiltins::default(),
        }
    }

    #[test]
    fn frozen_stage_rejects_global_log_file_before_logging_initializes() {
        let cli = stage_cli(Some(PathBuf::from("outside-candidate.ndjson")));
        let error = reject_stage_log_file_before_logging(&cli).unwrap_err();
        assert!(error.to_string().contains("rejects global --log-file"));
        assert!(reject_stage_log_file_before_logging(&stage_cli(None)).is_ok());
        let fixture = tempfile::tempdir().unwrap();
        let invocation_dir = InvocationDirectory::new(fixture.path()).unwrap();
        let homes = InvocationHomes::new(
            AppHome(fixture.path().join("settings")),
            Ok(CacheHome(fixture.path().join("cache"))),
        );
        let logging = stage_cli(None)
            .logging_config(&invocation_dir, &homes)
            .unwrap();
        assert!(logging.json_log_path.is_none() && logging.json_log_directory.is_none());
    }
}
