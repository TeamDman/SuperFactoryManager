use super::ServerAddArgs;
use super::ServerLaunchArgs;
use super::ServerListArgs;
use super::ServerRemoveArgs;
use crate::cli::resolved_catalog_projection::ResolvedCatalogProjection;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use eyre::Context;
use facet::Facet;
use figue as args;
use glob::Pattern;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::Parallelism;
use sfm_build::jdk::ResolvedJava;
use sfm_build::jdk::resolve_exact_java;
use sfm_build::jdk::resolve_java;
use sfm_build::popular_minecraft_versions::read_popular_minecraft_versions;
use sfm_core::branch_targets::MinecraftVersion;
use sfm_core::branch_targets::select_required_minecraft_versions;
use sfm_core::paths::AppHome;
use sfm_core::worktree::parse_version;
use std::collections::BTreeMap;
use std::env::join_paths;
use std::env::split_paths;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::fs::read_to_string;
use std::fs::write;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::thread;
use tracing::info;
use tracing::warn;

const SERVER_TARGETS_FILE: &str = "server_targets.tsv";
const DEFAULT_MINECRAFT_SERVER_PORT: u16 = 25_565;

#[derive(Debug, Clone)]
pub struct ServerTarget {
    pub path: PathBuf,
    pub mc_version: String,
}

/// Arguments for server instance tracking and management commands.
#[derive(Facet, Debug)]
pub struct ServerArgs {
    /// Server subcommand.
    #[facet(args::subcommand)]
    pub command: ServerCommand,
}

impl ServerArgs {
    /// # Errors
    ///
    /// Returns an error if the selected server command fails.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        search_path: &OsStr,
    ) -> eyre::Result<()> {
        self.command
            .invoke(host, invocation_dir, app_home, search_path)
    }
}

/// Server instance tracking and management commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum ServerCommand {
    /// Track server directories matching a glob pattern
    Add(ServerAddArgs),
    /// Untrack server directories matching a glob pattern
    Remove(ServerRemoveArgs),
    /// List tracked server directories matching a glob pattern
    List(ServerListArgs),
    /// Launch tracked servers with exact-major Java; local discovery is unpinned unless `--java-home` is supplied
    Launch(ServerLaunchArgs),
}

impl ServerCommand {
    /// # Errors
    ///
    /// This function will return an error if the operation fails.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        search_path: &OsStr,
    ) -> eyre::Result<()> {
        match self {
            ServerCommand::Add(args) => args.invoke(app_home),
            ServerCommand::Remove(args) => args.invoke(app_home),
            ServerCommand::List(args) => args.invoke(invocation_dir, app_home),
            ServerCommand::Launch(args) => args.invoke(host, invocation_dir, app_home, search_path),
        }
    }
}

/// Load tracked servers from persistence.
///
/// # Errors
///
/// Returns an error if persistence cannot be read.
pub fn load_server_targets(app_home: &AppHome) -> eyre::Result<Vec<ServerTarget>> {
    load_targets(SERVER_TARGETS_FILE, app_home)
}

pub(super) fn save_server_targets(
    targets: &[ServerTarget],
    app_home: &AppHome,
) -> eyre::Result<()> {
    save_targets(SERVER_TARGETS_FILE, targets, app_home)
}

pub(super) fn add_servers(glob_pattern: &str, app_home: &AppHome) -> eyre::Result<()> {
    let matched_dirs = expand_directories(glob_pattern)?;

    if matched_dirs.is_empty() {
        eyre::bail!("No directories matched glob: {glob_pattern}");
    }

    let mut targets = load_server_targets(app_home)?;
    let mut added = 0usize;
    let mut skipped = 0usize;

    for dir in matched_dirs {
        let Some(mc_version) = determine_mc_version_from_dir_name(&dir) else {
            warn!(
                path = %dir.display(),
                "Skipping directory: unable to infer MC version from directory name"
            );
            skipped += 1;
            continue;
        };

        if targets.iter().any(|target| target.path == dir) {
            skipped += 1;
            continue;
        }

        targets.push(ServerTarget {
            path: dir,
            mc_version,
        });
        added += 1;
    }

    targets.sort_by(|a, b| a.path.cmp(&b.path));
    save_server_targets(&targets, app_home)?;

    info!("Added {added} server target(s), skipped {skipped}.");
    Ok(())
}

pub(super) fn remove_servers(glob_pattern: &str, app_home: &AppHome) -> eyre::Result<()> {
    let mut targets = load_server_targets(app_home)?;
    let before = targets.len();

    let matcher = build_matcher(glob_pattern)?;
    targets.retain(|target| !matcher.matches(&normalize_for_match(&target.path)));

    let removed = before.saturating_sub(targets.len());
    save_server_targets(&targets, app_home)?;

    info!("Removed {removed} server target(s).");
    Ok(())
}

pub(super) fn list_servers(
    glob_pattern: &str,
    selection: WorkspaceTargetSelection,
    popular: bool,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<()> {
    let mut targets = load_server_targets(app_home)?;
    let matcher = build_matcher(glob_pattern)?;

    apply_target_filter(&mut targets, selection, invocation_dir, app_home)?;
    apply_popular_filter(&mut targets, popular, app_home)?;

    let filtered: Vec<ServerTarget> = targets
        .into_iter()
        .filter(|target| matcher.matches(&normalize_for_match(&target.path)))
        .collect();

    if filtered.is_empty() {
        info!("No tracked servers match {glob_pattern} and the selected target filter.");
        return Ok(());
    }

    for target in filtered {
        let port = read_server_port(&target.path)?;
        info!("{}\t{}\t{}", target.mc_version, port, target.path.display());
    }

    Ok(())
}

struct PreparedServerTarget {
    target: ServerTarget,
    java: ResolvedJava,
    path: OsString,
    port: u16,
}

#[expect(
    clippy::too_many_arguments,
    reason = "Server launch forwards the host environment, CLI filters, parallelism, and home context."
)]
pub(super) fn launch_servers(
    host: &MinecraftToolchainEnvironment,
    selection: WorkspaceTargetSelection,
    popular: bool,
    parallelism: Parallelism,
    java_home: Option<&Path>,
    invocation_dir: &Path,
    app_home: &AppHome,
    search_path: &OsStr,
) -> eyre::Result<()> {
    let mut targets = load_server_targets(app_home)?;

    if targets.is_empty() {
        info!("No tracked servers. Use `sfm server add <glob>`.");
        return Ok(());
    }

    apply_target_filter(&mut targets, selection, invocation_dir, app_home)?;
    apply_popular_filter(&mut targets, popular, app_home)?;

    if targets.is_empty() {
        info!("No tracked servers match the selected target filter.");
        return Ok(());
    }

    let prepared = prepare_server_targets(host, targets, java_home, search_path)?;
    if let Some(limit) = parallelism.limit()
        && prepared.len() > 1
    {
        ensure_distinct_server_ports(&prepared)?;
        run_prepared_servers_parallel(host, &prepared, limit)?;
    } else {
        for server in &prepared {
            run_prepared_server(host, server)?;
        }
    }

    info!("All selected servers exited successfully.");
    Ok(())
}

fn prepare_server_targets(
    host: &MinecraftToolchainEnvironment,
    targets: Vec<ServerTarget>,
    java_home: Option<&Path>,
    search_path: &OsStr,
) -> eyre::Result<Vec<PreparedServerTarget>> {
    let mut prepared = Vec::with_capacity(targets.len());
    for target in targets {
        let run_bat = target.path.join("run.bat");
        if !run_bat.exists() {
            eyre::bail!(
                "Missing run.bat for server target: {}",
                target.path.display()
            );
        }
        let java = resolve_server_java(
            host,
            java_home,
            required_server_java_release(&target.mc_version)?,
        )?;
        let path = prepend_java_to_path(&java.executable, search_path)?;
        let port = read_server_port(&target.path)?;
        prepared.push(PreparedServerTarget {
            target,
            java,
            path,
            port,
        });
    }
    Ok(prepared)
}

fn run_prepared_servers_parallel(
    host: &MinecraftToolchainEnvironment,
    prepared: &[PreparedServerTarget],
    limit: usize,
) -> eyre::Result<()> {
    let worker_count = limit.min(prepared.len());
    let next = AtomicUsize::new(0);
    let failures = thread::scope(|scope| -> eyre::Result<Vec<String>> {
        let mut handles = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            handles.push(scope.spawn(|| {
                let mut local_failures = Vec::new();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(server) = prepared.get(index) else {
                        break;
                    };
                    if let Err(error) = run_prepared_server(host, server) {
                        local_failures.push(format!("{}: {error:#}", server.target.mc_version));
                    }
                }
                local_failures
            }));
        }
        let mut all_failures = Vec::new();
        for handle in handles {
            let local_failures = handle.join().map_err(|payload| {
                let message = payload
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied());
                message.map_or_else(
                    || eyre::eyre!("server launch worker thread panicked"),
                    |message| eyre::eyre!("server launch worker thread panicked: {message}"),
                )
            })?;
            all_failures.extend(local_failures);
        }
        Ok(all_failures)
    })?;
    eyre::ensure!(
        failures.is_empty(),
        "One or more servers failed:\n{}",
        failures.join("\n")
    );
    Ok(())
}

fn run_prepared_server(
    host: &MinecraftToolchainEnvironment,
    prepared: &PreparedServerTarget,
) -> eyre::Result<()> {
    let target = &prepared.target;
    let run_bat = target.path.join("run.bat");
    info!(
        path = %target.path.display(),
        mc_version = %target.mc_version,
        port = prepared.port,
        java = %prepared.java.executable.display(),
        java_selection = %prepared.java.selection,
        lockfile_associated = false,
        "Launching tracked server"
    );
    let mut command = if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/C", "run.bat"]);
        command
    } else {
        Command::new(&run_bat)
    };
    host.configure_java_process(&mut command);
    command.current_dir(&target.path);
    command.env("PATH", &prepared.path);
    if let Some(home) = &prepared.java.home {
        command.env("JAVA_HOME", home);
    }
    let status = command.status().wrap_err_with(|| {
        format!(
            "Failed to execute run.bat for server target: {}",
            target.path.display()
        )
    })?;
    if !status.success() {
        eyre::bail!(
            "Server exited unsuccessfully for {} with status {:?}",
            target.path.display(),
            status.code()
        );
    }
    Ok(())
}

fn read_server_port(server_dir: &Path) -> eyre::Result<u16> {
    let properties_path = server_dir.join("server.properties");
    if !properties_path.is_file() {
        return Ok(DEFAULT_MINECRAFT_SERVER_PORT);
    }
    let content = read_to_string(&properties_path)
        .wrap_err_with(|| format!("Failed to read {}", properties_path.display()))?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        if key.trim() == "server-port" {
            let port_text = value.trim();
            if port_text.is_empty() {
                return Ok(DEFAULT_MINECRAFT_SERVER_PORT);
            }
            return port_text.parse::<u16>().wrap_err_with(|| {
                format!(
                    "Invalid server-port '{port_text}' in {}",
                    properties_path.display()
                )
            });
        }
    }
    Ok(DEFAULT_MINECRAFT_SERVER_PORT)
}

fn ensure_distinct_server_ports(prepared: &[PreparedServerTarget]) -> eyre::Result<()> {
    let mut by_port: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    for server in prepared {
        by_port.entry(server.port).or_default().push(format!(
            "{} ({})",
            server.target.mc_version,
            server.target.path.display()
        ));
    }
    let collisions: Vec<String> = by_port
        .into_iter()
        .filter(|(_, entries)| entries.len() > 1)
        .map(|(port, entries)| format!("port {port}: {}", entries.join(", ")))
        .collect();
    eyre::ensure!(
        collisions.is_empty(),
        "Cannot launch tracked servers in parallel because multiple servers share the same server-port in server.properties:\n{}",
        collisions.join("\n")
    );
    Ok(())
}

fn apply_popular_filter(
    targets: &mut Vec<ServerTarget>,
    popular: bool,
    app_home: &AppHome,
) -> eyre::Result<()> {
    if !popular {
        return Ok(());
    }
    let popular_versions = read_popular_minecraft_versions(app_home)?;
    eyre::ensure!(
        !popular_versions.is_empty(),
        "No popular Minecraft versions cached. Use `sfm curseforge popular add <version>` or `sfm curseforge popular sync` first."
    );
    targets.retain(|target| {
        popular_versions
            .iter()
            .any(|version| version.as_str() == target.mc_version)
    });
    Ok(())
}

#[derive(Debug, Eq, PartialEq)]
enum ServerJavaSource<'a> {
    ExplicitHome(&'a Path),
    UnpinnedLocalDiscovery,
}

fn server_java_source(java_home: Option<&Path>) -> ServerJavaSource<'_> {
    java_home.map_or(
        ServerJavaSource::UnpinnedLocalDiscovery,
        ServerJavaSource::ExplicitHome,
    )
}

fn resolve_server_java(
    host: &MinecraftToolchainEnvironment,
    java_home: Option<&Path>,
    required_major: u32,
) -> eyre::Result<ResolvedJava> {
    let java = match server_java_source(java_home) {
        ServerJavaSource::ExplicitHome(home) => resolve_java(host, Some(home), required_major)?,
        ServerJavaSource::UnpinnedLocalDiscovery => resolve_exact_java(host, required_major)?,
    };
    ensure_exact_server_java_major(&java, required_major)?;
    Ok(java)
}

fn ensure_exact_server_java_major(java: &ResolvedJava, required_major: u32) -> eyre::Result<()> {
    if java.major_version != required_major {
        eyre::bail!(
            "Tracked server requires Java {required_major} exactly, but selected Java {} at {}",
            java.major_version,
            java.executable.display()
        );
    }
    Ok(())
}

fn required_server_java_release(mc_version: &str) -> eyre::Result<u32> {
    let version = MinecraftVersion::parse(mc_version)?;
    if version >= MinecraftVersion::parse("26.0.0")? {
        Ok(25)
    } else if version >= MinecraftVersion::parse("1.21")? {
        Ok(21)
    } else {
        Ok(17)
    }
}

fn prepend_java_to_path(java_executable: &Path, search_path: &OsStr) -> eyre::Result<OsString> {
    let Some(java_bin) = java_executable.parent() else {
        eyre::bail!(
            "Java executable has no parent directory: {}",
            java_executable.display()
        );
    };
    let mut paths = split_paths(search_path).collect::<Vec<_>>();
    paths.insert(0, java_bin.to_path_buf());
    join_paths(paths)
        .wrap_err_with(|| format!("Failed to prepend Java bin to PATH: {}", java_bin.display()))
}

fn apply_target_filter(
    targets: &mut Vec<ServerTarget>,
    selection: WorkspaceTargetSelection,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<()> {
    match selection {
        WorkspaceTargetSelection::Branch(branch) => {
            let query = branch.into_query(app_home)?;
            let versions = select_required_minecraft_versions(&query, app_home)?;
            targets.retain(|target| {
                versions
                    .iter()
                    .any(|version| version.as_str() == target.mc_version)
            });
        }
        WorkspaceTargetSelection::Projection {
            selector,
            repo_root,
        } => {
            let versions = ResolvedCatalogProjection::resolve_minecraft_versions(
                &selector,
                repo_root.as_deref(),
                invocation_dir,
                app_home,
            )?;
            targets.retain(|target| versions.contains(target.mc_version.as_str()));
        }
    }

    Ok(())
}

fn load_targets(file_name: &str, app_home: &AppHome) -> eyre::Result<Vec<ServerTarget>> {
    let path = app_home.file_path(file_name);
    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = read_to_string(&path)
        .wrap_err_with(|| format!("Failed to read targets file: {}", path.display()))?;

    let mut out = Vec::new();
    for line in content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let Some((mc_version, path_text)) = line.split_once('\t') else {
            continue;
        };
        out.push(ServerTarget {
            path: PathBuf::from(path_text),
            mc_version: mc_version.to_string(),
        });
    }

    Ok(out)
}

fn save_targets(file_name: &str, targets: &[ServerTarget], app_home: &AppHome) -> eyre::Result<()> {
    app_home.ensure_dir()?;

    let mut lines = Vec::with_capacity(targets.len());
    for target in targets {
        lines.push(format!("{}\t{}", target.mc_version, target.path.display()));
    }

    let body = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };

    let path = app_home.file_path(file_name);
    write(&path, body)
        .wrap_err_with(|| format!("Failed to write targets file: {}", path.display()))?;

    info!(path = %path.display(), count = targets.len(), "Saved tracked targets");
    Ok(())
}

pub(super) fn expand_directories(glob_pattern: &str) -> eyre::Result<Vec<PathBuf>> {
    let mut out = Vec::new();

    for entry in glob::glob(glob_pattern)
        .wrap_err_with(|| format!("Invalid glob pattern: {glob_pattern}"))?
    {
        let candidate = entry.wrap_err("Failed to resolve glob match")?;
        if !candidate.is_dir() {
            continue;
        }

        let canonical = dunce::canonicalize(&candidate)
            .wrap_err_with(|| format!("Failed to canonicalize path: {}", candidate.display()))?;
        out.push(canonical);
    }

    out.sort();
    out.dedup();
    Ok(out)
}

pub(super) fn build_matcher(glob_pattern: &str) -> eyre::Result<Pattern> {
    let normalized = glob_pattern.replace('\\', "/");
    Pattern::new(&normalized)
        .wrap_err_with(|| format!("Invalid glob pattern for remove/list: {glob_pattern}"))
}

pub(super) fn determine_mc_version_from_dir_name(dir_path: &Path) -> Option<String> {
    let file_name = dir_path.file_name()?.to_str()?;
    let token = extract_version_token(file_name)?;

    let (major, minor, patch_version) = parse_version(&token)?;
    Some(if patch_version == 0 {
        format!("{major}.{minor}")
    } else {
        format!("{major}.{minor}.{patch_version}")
    })
}

fn extract_version_token(input: &str) -> Option<String> {
    let mut current = String::new();
    let mut tokens = Vec::new();

    for ch in input.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(current.clone());
            current.clear();
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
        .into_iter()
        .find(|token| parse_version(token).is_some())
}

pub(super) fn normalize_for_match(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::ServerJavaSource;
    use super::ensure_exact_server_java_major;
    use super::required_server_java_release;
    use super::server_java_source;
    use sfm_build::jdk::ResolvedJava;
    use std::path::Path;
    use std::path::PathBuf;

    #[test]
    fn server_java_release_tracks_minecraft_lines() {
        assert_eq!(required_server_java_release("1.20.4").unwrap(), 17);
        assert_eq!(required_server_java_release("1.21").unwrap(), 21);
        assert_eq!(required_server_java_release("1.21.1").unwrap(), 21);
        assert_eq!(required_server_java_release("26.1.2").unwrap(), 25);
    }

    #[test]
    fn standalone_server_source_never_infers_a_branch_pin() {
        assert_eq!(
            server_java_source(None),
            ServerJavaSource::UnpinnedLocalDiscovery
        );
        assert_eq!(
            server_java_source(Some(Path::new("test-jdk"))),
            ServerJavaSource::ExplicitHome(Path::new("test-jdk"))
        );
    }

    #[test]
    fn explicit_server_java_home_must_match_each_target_major_exactly() {
        let java = ResolvedJava {
            executable: PathBuf::from("test-jdk/bin/java"),
            home: Some(PathBuf::from("test-jdk")),
            version_output: "openjdk version \"21.0.9\"".to_owned(),
            major_version: 21,
            selection: "explicit-java-home".to_owned(),
            pin_url: None,
            pin_sha512: None,
        };

        ensure_exact_server_java_major(&java, 21).expect("Java 21 target accepts Java 21");
        let error = ensure_exact_server_java_major(&java, 17)
            .expect_err("Java 17 target rejects a newer explicit Java home");
        assert!(error.to_string().contains("requires Java 17 exactly"));
        let error = ensure_exact_server_java_major(&java, 25)
            .expect_err("Java 25 target rejects an older explicit Java home");
        assert!(error.to_string().contains("requires Java 25 exactly"));
    }

    #[test]
    fn parallel_launch_rejects_duplicate_server_ports_and_accepts_distinct_ports()
    -> eyre::Result<()> {
        use super::PreparedServerTarget;
        use super::ServerTarget;
        use super::ensure_distinct_server_ports;
        use super::read_server_port;
        use std::ffi::OsString;
        use std::fs;

        let dir = tempfile::tempdir()?;
        let a = dir.path().join("1.19.2");
        let b = dir.path().join("1.21.1");
        fs::create_dir_all(&a)?;
        fs::create_dir_all(&b)?;
        fs::write(a.join("server.properties"), "server-port=25192\n")?;
        fs::write(b.join("server.properties"), "server-port=25192\n")?;
        assert_eq!(read_server_port(&a)?, 25_192);
        assert_eq!(read_server_port(&dir.path().join("missing"))?, 25_565);

        let dummy_java = || ResolvedJava {
            executable: PathBuf::from("test-jdk/bin/java"),
            home: Some(PathBuf::from("test-jdk")),
            version_output: "openjdk version \"21.0.9\"".to_owned(),
            major_version: 21,
            selection: "test".to_owned(),
            pin_url: None,
            pin_sha512: None,
        };
        let mut prepared = vec![
            PreparedServerTarget {
                target: ServerTarget {
                    path: a,
                    mc_version: "1.19.2".to_owned(),
                },
                java: dummy_java(),
                path: OsString::new(),
                port: 25_192,
            },
            PreparedServerTarget {
                target: ServerTarget {
                    path: b,
                    mc_version: "1.21.1".to_owned(),
                },
                java: dummy_java(),
                path: OsString::new(),
                port: 25_192,
            },
        ];
        let error = ensure_distinct_server_ports(&prepared)
            .expect_err("duplicate ports must fail fast before launching");
        assert!(error.to_string().contains("port 25192"));

        prepared[1].port = 25_211;
        ensure_distinct_server_ports(&prepared)?;
        Ok(())
    }
}
