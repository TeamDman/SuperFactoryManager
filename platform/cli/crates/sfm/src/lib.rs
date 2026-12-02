use crate::jar_build::MinecraftToolchainEnvironment;
pub use sfm_core::artifact_lock;
pub use sfm_core::branch_targets;
pub use sfm_core::cancellation;
use std::env;
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
#[cfg(windows)]
use teamy_windows::console;
#[cfg(windows)]
use teamy_windows::string;
pub mod cli;
pub use sfm_build::curseforge;
pub(crate) use sfm_build::dependency_classfile_stubs;
pub(crate) use sfm_build::dependency_inventory;
pub(crate) use sfm_build::dependency_locked_sources;
pub(crate) use sfm_build::dependency_sources;
pub use sfm_build::jar_build;
pub use sfm_build::jdk;
pub(crate) use sfm_build::jdk_artifact_cache;
pub(crate) use sfm_build::jdk_install_control;
pub use sfm_container::container_build;
pub use sfm_core::colour;
pub(crate) use sfm_core::duration_watchdog;
pub(crate) use sfm_core::file_identity;
#[cfg(test)]
pub(crate) use sfm_core::git_fixture;
pub(crate) use sfm_core::git_read;
pub use sfm_core::github_issue_tracker_url;
pub use sfm_core::github_username;
pub use sfm_core::gradle_dot_properties_file_content;
pub use sfm_core::gradle_properties_key;
pub use sfm_core::gradle_properties_value;
pub use sfm_core::gradle_properties_version_edit;
pub use sfm_core::java_identifier;
pub use sfm_core::java_package_name;
pub use sfm_core::jdk_preferences;
pub use sfm_java_analysis::java_analysis;
pub mod logging;
pub use sfm_build::modrinth;
pub use sfm_core::minecraft_date_version_pair_proxy;
pub use sfm_core::minecraft_mapping_version;
pub use sfm_core::minecraft_mapping_version_proxy;
pub use sfm_core::mod_authors;
pub use sfm_core::mod_authors_csv_proxy;
pub use sfm_core::mod_description;
pub use sfm_core::mod_group_id;
pub use sfm_core::mod_id;
pub use sfm_core::mod_issue_tracker;
pub use sfm_core::mod_name;
pub use sfm_core::mod_software_license;
pub use sfm_core::mod_version;
pub use sfm_core::one_password;
pub mod panic;
pub use sfm_build::prism;
pub use sfm_build::source_archive;
pub use sfm_build::source_cache;
pub(crate) use sfm_build::source_decompile;
pub use sfm_build::source_git;
pub(crate) use sfm_build::source_maven;
pub use sfm_core::paths;
pub(crate) use sfm_core::payload_fetcher;
pub use sfm_core::raw_gradle_properties_document;
pub use sfm_core::semver_version_bound;
pub use sfm_core::semver_version_range;
pub use sfm_core::sfm_gradle_dot_properties_file_content;
pub use sfm_core::sfm_mod_authors;
pub use sfm_core::sfm_mod_description;
pub use sfm_core::sfm_mod_group_id;
pub use sfm_core::sfm_mod_id;
pub use sfm_core::sfm_mod_issue_tracker;
pub use sfm_core::sfm_mod_name;
pub use sfm_core::sfm_mod_software_license;
pub use sfm_core::sfm_mod_version;
pub use sfm_core::sfm_path;
pub use sfm_core::software_license;
pub use sfm_core::software_license_declaration;
pub use sfm_projection::source_audit;
pub use sfm_release_review::release_report;
pub use sfm_release_review::release_review_capture;
pub use sfm_release_review::release_review_git;
pub use sfm_release_review::release_review_java_diff;
pub use sfm_release_review::release_review_ledger;
pub use sfm_release_review::release_review_ledger_resolve;
pub use sfm_release_review::release_review_materialize;
pub use sfm_release_review::release_review_source_probe;
pub use sfm_release_review::release_review_surface_v1;
pub use sfm_release_review::release_review_text_diff;
pub use sfm_release_review::release_review_v1;
pub use sfm_release_review::release_review_working_tree;
pub use sfm_release_review::release_review_working_tree_materialize;
pub use sfm_release_review::review_session_v1;
pub use sfm_release_review::review_session_v2;
pub use sfm_release_review::source_comparison;
pub mod source_projection;
pub(crate) use sfm_build::source_provider;
mod startup_argv;
pub use sfm_core::syntax_highlight;
pub use sfm_core::terminal_output;
pub use sfm_core::worktree;
pub use sfm_lockfile::toolchain_lockfile_schema;
pub(crate) use sfm_lockfile::toolchain_lockfile_write;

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
        sfm_build::GIT_REVISION,
        built_at,
    )
}

fn select_invocation_homes(
    cli: &mut Cli,
    invocation_dir: &InvocationDirectory,
) -> eyre::Result<cli::InvocationHomes> {
    let platform_dirs =
        directories_next::ProjectDirs::from("", "teamdman", paths::APP_HOME_DIR_NAME);
    let app_override = env::var_os(paths::APP_HOME_ENV_VAR);
    let app_home = paths::AppHome::resolve(
        invocation_dir,
        app_override.as_deref().map(Path::new),
        platform_dirs
            .as_ref()
            .map(directories_next::ProjectDirs::config_dir),
    )?;
    let cache_home = paths::CacheHome::resolve(
        &app_home,
        env::var_os(paths::APP_CACHE_ENV_VAR).map(PathBuf::from),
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
        .with_available_parallelism(thread::available_parallelism().unwrap_or(NonZeroUsize::MIN))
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
        cli::Command::Github(_) | cli::Command::Source(_) => {
            homes.with_github_notes_directory(temporary_directory)
        }
        _ => homes,
    };

    Ok(homes)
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

    let cwd = env::current_dir()?;
    let invocation_dir = InvocationDirectory::new(&cwd)?;
    let homes = select_invocation_homes(&mut cli, &invocation_dir)?;
    let mut logging = cli.logging_config(&invocation_dir, &homes)?;
    logging.environment = logging::LoggingEnvironment {
        rust_log: env::var("RUST_LOG").ok(),
        terminal_color: io::IsTerminal::is_terminal(&io::stderr())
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
