use super::ClientAddArgs;
use super::ClientGetInstancesDirArgs;
use super::ClientGetLauncherArgs;
use super::ClientLaunchArgs;
use super::ClientListArgs;
use super::ClientOpenArgs;
use super::ClientRemoveArgs;
use super::ClientSetInstancesDirArgs;
use super::ClientSetLauncherArgs;
use super::ClientSyncArgs;
use crate::cli::InvocationHomes;
use crate::cli::jar::JarUpdateClientsArgs;
use crate::cli::jar::resolve_client_mods_dir;
use crate::cli::resolved_catalog_projection::ResolvedCatalogProjection;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use eyre::Context;
use facet::Facet;
use figue as args;
use glob::Pattern;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::prism::PrismComponent;
use sfm_build::prism::PrismInstancePlan;
use sfm_build::prism::PrismLoaderSelection;
use sfm_build::prism::instance_plan_for_projection;
use sfm_build::prism::instance_plan_for_target;
use sfm_core::branch_targets::select_required_minecraft_versions;
use sfm_core::branch_targets::select_required_worktree_targets;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;
use sfm_core::worktree::parse_version;
use std::fs::create_dir_all;
use std::fs::read_to_string;
use std::fs::write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use tracing::debug;
use tracing::info;
use tracing::warn;

const CLIENT_TARGETS_FILE: &str = "client_targets.tsv";
const CLIENT_LAUNCHER_FILE: &str = "client_launcher.txt";
const CLIENT_INSTANCES_DIR_FILE: &str = "client_instances_dir.txt";

#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Debug, Clone)]
pub struct ClientTarget {
    pub path: PathBuf,
    pub mc_version: String,
}

/// Arguments for client instance tracking and management commands.
#[derive(Facet, Debug)]
pub struct ClientArgs {
    /// Client subcommand.
    #[facet(args::subcommand)]
    pub command: ClientCommand,
}

impl ClientArgs {
    /// # Errors
    ///
    /// Returns an error if the selected client command fails.
    pub fn invoke(self, invocation_dir: &Path, homes: &InvocationHomes) -> eyre::Result<()> {
        self.command.invoke(invocation_dir, homes)
    }
}

/// Client instance tracking and management commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum ClientCommand {
    /// Track client directories matching a glob pattern
    Add(ClientAddArgs),
    /// Untrack client directories matching a glob pattern
    Remove(ClientRemoveArgs),
    /// List tracked client directories matching a glob pattern
    List(ClientListArgs),
    /// Set the launcher executable path used by `client open` and `client launch`
    SetLauncher(ClientSetLauncherArgs),
    /// Show the configured launcher executable path
    GetLauncher(ClientGetLauncherArgs),
    /// Set the Prism Launcher instances directory managed by `client sync`
    SetInstancesDir(ClientSetInstancesDirArgs),
    /// Show the configured Prism Launcher instances directory
    GetInstancesDir(ClientGetInstancesDirArgs),
    /// Create, track, and update SFM verification client instances
    Sync(ClientSyncArgs),
    /// Open configured client launcher detached without launching an instance
    Open(ClientOpenArgs),
    /// Launch tracked Prism client instances and wait for each launcher invocation
    Launch(ClientLaunchArgs),
}

impl ClientCommand {
    /// # Errors
    ///
    /// This function will return an error if the operation fails.
    pub fn invoke(self, invocation_dir: &Path, homes: &InvocationHomes) -> eyre::Result<()> {
        match self {
            ClientCommand::Add(args) => args.invoke(homes.app_home()),
            ClientCommand::Remove(args) => args.invoke(homes.app_home()),
            ClientCommand::List(args) => args.invoke(homes.app_home()),
            ClientCommand::SetLauncher(args) => args.invoke(homes.app_home()),
            ClientCommand::GetLauncher(args) => args.invoke(homes.app_home()),
            ClientCommand::SetInstancesDir(args) => args.invoke(homes.app_home()),
            ClientCommand::GetInstancesDir(args) => args.invoke(homes.app_home()),
            ClientCommand::Sync(args) => args.invoke(
                homes.host(),
                invocation_dir,
                homes.app_home(),
                homes.cache_home()?,
            ),
            ClientCommand::Open(args) => args.invoke(homes.app_home()),
            ClientCommand::Launch(args) => args.invoke(invocation_dir, homes.app_home()),
        }
    }
}

/// Load tracked clients from persistence.
///
/// # Errors
///
/// Returns an error if persistence cannot be read.
pub fn load_client_targets(app_home: &AppHome) -> eyre::Result<Vec<ClientTarget>> {
    load_targets(CLIENT_TARGETS_FILE, app_home)
}

pub(super) fn save_client_targets(
    targets: &[ClientTarget],
    app_home: &AppHome,
) -> eyre::Result<()> {
    save_targets(CLIENT_TARGETS_FILE, targets, app_home)
}

pub(super) fn add_clients(glob_pattern: &str, app_home: &AppHome) -> eyre::Result<()> {
    let matched_dirs = expand_directories(glob_pattern)?;

    if matched_dirs.is_empty() {
        eyre::bail!("No directories matched glob: {glob_pattern}");
    }

    let mut targets = load_client_targets(app_home)?;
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

        targets.push(ClientTarget {
            path: dir,
            mc_version,
        });
        added += 1;
    }

    targets.sort_by(|a, b| a.path.cmp(&b.path));
    save_client_targets(&targets, app_home)?;

    info!("Added {added} client target(s), skipped {skipped}.");
    Ok(())
}

pub(super) fn remove_clients(glob_pattern: &str, app_home: &AppHome) -> eyre::Result<()> {
    let mut targets = load_client_targets(app_home)?;
    let before = targets.len();

    let matcher = build_matcher(glob_pattern)?;
    targets.retain(|target| !matcher.matches(&normalize_for_match(&target.path)));

    let removed = before.saturating_sub(targets.len());
    save_client_targets(&targets, app_home)?;

    info!("Removed {removed} client target(s).");
    Ok(())
}

pub(super) fn list_clients(glob_pattern: &str, app_home: &AppHome) -> eyre::Result<()> {
    let targets = load_client_targets(app_home)?;
    let matcher = build_matcher(glob_pattern)?;

    let filtered: Vec<ClientTarget> = targets
        .into_iter()
        .filter(|target| matcher.matches(&normalize_for_match(&target.path)))
        .collect();

    if filtered.is_empty() {
        info!("No tracked clients match {glob_pattern}.");
        return Ok(());
    }

    for target in filtered {
        info!("{}\t{}", target.mc_version, target.path.display());
    }

    Ok(())
}

pub(super) fn set_launcher(path: &Path, app_home: &AppHome) -> eyre::Result<()> {
    let canonical = dunce::canonicalize(path)
        .wrap_err_with(|| format!("Failed to canonicalize launcher path: {}", path.display()))?;

    if !canonical.is_file() {
        eyre::bail!("Launcher path is not a file: {}", canonical.display());
    }

    app_home.ensure_dir()?;
    let launcher_file = app_home.file_path(CLIENT_LAUNCHER_FILE);

    write(&launcher_file, canonical.display().to_string())
        .wrap_err_with(|| format!("Failed to write launcher file: {}", launcher_file.display()))?;

    info!(path = %canonical.display(), "Set client launcher path");
    Ok(())
}

pub(super) fn launch_clients(
    selection: WorkspaceTargetSelection,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<()> {
    let launcher = get_launcher_path(app_home)?;
    let instances_dir = get_instances_dir_path(app_home)?;
    let prism_data_dir = instances_dir.parent().ok_or_else(|| {
        eyre::eyre!(
            "Configured client instances directory has no parent data directory: {}",
            instances_dir.display()
        )
    })?;
    let mut targets = load_client_targets(app_home)?;

    if targets.is_empty() {
        info!("No tracked clients. Use `sfm client sync --projection <selector>`.");
        return Ok(());
    }

    apply_target_filter(&mut targets, selection, invocation_dir, app_home)?;

    if targets.is_empty() {
        info!("No tracked clients match the selected target filter.");
        return Ok(());
    }

    let prism_data_dir_text = prism_data_dir.to_string_lossy().to_string();

    for target in targets {
        let instance_id = target
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                eyre::eyre!(
                    "Unable to infer Prism instance id from path: {}",
                    target.path.display()
                )
            })?;

        info!(
            path = %target.path.display(),
            mc_version = %target.mc_version,
            instance_id,
            "Launching client"
        );

        let args = [
            "--dir",
            prism_data_dir_text.as_str(),
            "--launch",
            instance_id,
        ];
        debug!(
            executable = %launcher.display(),
            args = ?args,
            "Executing Prism launcher command"
        );

        let status = Command::new(&launcher)
            .args(args)
            .status()
            .wrap_err_with(|| {
                format!(
                    "Failed to launch Prism instance {instance_id} with launcher: {}",
                    launcher.display()
                )
            })?;

        if !status.success() {
            eyre::bail!(
                "Client launcher exited unsuccessfully for {} with status {:?}",
                target.path.display(),
                status.code()
            );
        }

        debug!(
            executable = %launcher.display(),
            instance_id,
            status = ?status.code(),
            "Prism launcher command completed"
        );
    }

    info!(
        "All selected Prism launch commands completed successfully. Prism may keep Minecraft running after the CLI handoff exits."
    );
    Ok(())
}

pub(super) fn get_launcher(app_home: &AppHome) -> eyre::Result<()> {
    let launcher = get_launcher_path(app_home)?;
    stdout_line(launcher.display())
}

pub(super) fn open_client_launcher(app_home: &AppHome) -> eyre::Result<()> {
    let launcher = get_launcher_path(app_home)?;

    let mut command = Command::new(&launcher);

    #[cfg(windows)]
    command.creation_flags(DETACHED_PROCESS);

    command
        .spawn()
        .wrap_err_with(|| format!("Failed to open client launcher: {}", launcher.display()))?;

    info!(path = %launcher.display(), "Opened client launcher detached");
    Ok(())
}

pub(super) fn set_instances_dir(path: &Path, app_home: &AppHome) -> eyre::Result<()> {
    create_dir_all(path)
        .wrap_err_with(|| format!("Failed to create instances directory: {}", path.display()))?;
    let canonical = dunce::canonicalize(path).wrap_err_with(|| {
        format!(
            "Failed to canonicalize instances directory: {}",
            path.display()
        )
    })?;

    if !canonical.is_dir() {
        eyre::bail!("Instances path is not a directory: {}", canonical.display());
    }

    app_home.ensure_dir()?;
    let instances_dir_file = app_home.file_path(CLIENT_INSTANCES_DIR_FILE);

    write(&instances_dir_file, canonical.display().to_string()).wrap_err_with(|| {
        format!(
            "Failed to write instances directory file: {}",
            instances_dir_file.display()
        )
    })?;

    info!(path = %canonical.display(), "Set client instances directory");
    Ok(())
}

pub(super) fn get_instances_dir(app_home: &AppHome) -> eyre::Result<()> {
    let instances_dir = get_instances_dir_path(app_home)?;
    stdout_line(instances_dir.display())
}

pub(super) fn sync_clients(
    host: &MinecraftToolchainEnvironment,
    selection: WorkspaceTargetSelection,
    loader_selection: PrismLoaderSelection,
    java_home: Option<&Path>,
    invocation_dir: &Path,
    app_home: &AppHome,
    cache_home: &CacheHome,
) -> eyre::Result<()> {
    let prism_instances_root = get_instances_dir_path(app_home)?;
    let instance_plans = match selection {
        WorkspaceTargetSelection::Branch(branch) => {
            let query = branch.into_query(app_home)?;
            let targets_to_sync = select_required_worktree_targets(&query, app_home)?;
            let mut plans = Vec::with_capacity(targets_to_sync.len());
            for target in targets_to_sync {
                if target.mc_version.is_none() {
                    continue;
                }
                plans.push(instance_plan_for_target(
                    host,
                    &target,
                    loader_selection,
                    java_home,
                    cache_home,
                )?);
            }
            plans
        }
        WorkspaceTargetSelection::Projection {
            selector,
            repo_root,
        } => {
            let projections = ResolvedCatalogProjection::resolve_glob(
                &selector,
                repo_root.as_deref(),
                invocation_dir,
                app_home,
            )?;
            ResolvedCatalogProjection::ensure_unique_minecraft_versions(&selector, &projections)?;
            let mut plans = Vec::with_capacity(projections.len());
            for projection in projections {
                plans.push(instance_plan_for_projection(
                    host,
                    &projection.key,
                    &projection.project_root,
                    &projection.minecraft_version,
                    loader_selection,
                    java_home,
                    cache_home,
                )?);
            }
            plans
        }
    };

    let mut targets = load_client_targets(app_home)?;
    let mut created = 0usize;
    let mut added = 0usize;
    let mut existing = 0usize;

    for instance_plan in instance_plans {
        let mc_version = instance_plan.minecraft_version.clone();
        let instance_dir = prism_instances_root.join(format!("sfm-{mc_version}"));
        let mods_dir = resolve_client_mods_dir(&instance_dir, &mc_version)?;

        if instance_dir.exists() {
            existing += 1;
        } else {
            created += 1;
        }

        create_dir_all(&mods_dir).wrap_err_with(|| {
            format!(
                "Failed to create client instance mods directory: {}",
                mods_dir.display()
            )
        })?;
        write_prism_instance_metadata(&instance_dir, &instance_plan)?;

        if !targets.iter().any(|target| target.path == instance_dir) {
            targets.push(ClientTarget {
                path: instance_dir,
                mc_version,
            });
            added += 1;
        }
    }

    targets.sort_by(|a, b| a.path.cmp(&b.path));
    save_client_targets(&targets, app_home)?;
    JarUpdateClientsArgs.invoke(app_home)?;

    info!(
        "Synchronized client instances: created {created}, existing {existing}, newly tracked {added}."
    );
    Ok(())
}

fn write_prism_instance_metadata(
    instance_dir: &Path,
    plan: &PrismInstancePlan,
) -> eyre::Result<()> {
    let mc_version = &plan.minecraft_version;
    let instance_name = format!("sfm-{mc_version}");
    let java_path = prism_path(&javaw_path(plan));
    let java_home = plan
        .java
        .home
        .as_ref()
        .map_or_else(String::new, |home| prism_path(home));
    let instance_cfg = format!(
        "[General]\nConfigVersion=1.3\nInstanceType=OneSix\niconKey=default\nname={instance_name}\nManagedPack=false\nOverrideJavaLocation=true\nJavaPath={java_path}\nJavaArchitecture=64\nJavaRealArchitecture=amd64\nJavaTimestamp=0\nJavaVersion={java_version}\nJavaHome={java_home}\n\n",
        java_version = plan.java.major_version
    );
    let mmc_pack = write_mmc_pack_json(plan);

    write(instance_dir.join("instance.cfg"), instance_cfg)
        .wrap_err_with(|| format!("Failed to write instance.cfg in {}", instance_dir.display()))?;
    write(instance_dir.join("mmc-pack.json"), mmc_pack).wrap_err_with(|| {
        format!(
            "Failed to write mmc-pack.json in {}",
            instance_dir.display()
        )
    })?;

    Ok(())
}

fn write_mmc_pack_json(plan: &PrismInstancePlan) -> String {
    let mut components = Vec::new();
    components.push(format!(
        r#"        {{
            "cachedName": "Minecraft",
            "cachedVersion": "{mc_version}",
            "important": true,
            "uid": "net.minecraft",
            "version": "{mc_version}"
        }}"#,
        mc_version = plan.minecraft_version
    ));

    if let Some(lwjgl) = &plan.lwjgl {
        components.push(format_prism_component(lwjgl));
    }

    components.push(format!(
        r#"        {{
            "cachedName": "{loader_name}",
            "cachedRequires": [
                {{
                    "equals": "{mc_version}",
                    "uid": "net.minecraft"
                }}
            ],
            "cachedVersion": "{loader_version}",
            "uid": "{loader_uid}",
            "version": "{loader_version}"
        }}"#,
        mc_version = plan.minecraft_version,
        loader_name = plan.loader.cached_name,
        loader_uid = plan.loader.uid,
        loader_version = plan.loader.version
    ));

    format!(
        r#"{{
    "components": [
{components}
    ],
    "formatVersion": 1
}}
"#,
        components = components.join(",\n")
    )
}

fn format_prism_component(component: &PrismComponent) -> String {
    let dependency_only = if component.dependency_only {
        "\n            \"dependencyOnly\": true,"
    } else {
        ""
    };
    format!(
        r#"        {{{dependency_only}
            "cachedName": "{cached_name}",
            "cachedVersion": "{version}",
            "uid": "{uid}",
            "version": "{version}"
        }}"#,
        cached_name = component.cached_name,
        uid = component.uid,
        version = component.version
    )
}

fn javaw_path(plan: &PrismInstancePlan) -> PathBuf {
    plan.java.home.as_ref().map_or_else(
        || plan.java.executable.clone(),
        |home| {
            home.join("bin")
                .join(if cfg!(windows) { "javaw.exe" } else { "java" })
        },
    )
}

fn prism_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(super) fn get_launcher_path(app_home: &AppHome) -> eyre::Result<PathBuf> {
    let launcher_file = app_home.file_path(CLIENT_LAUNCHER_FILE);
    if !launcher_file.exists() {
        eyre::bail!("Client launcher not set. Use `sfm client set-launcher <path>` first.");
    }

    let content = read_to_string(&launcher_file)
        .wrap_err_with(|| format!("Failed to read launcher file: {}", launcher_file.display()))?;
    let path = PathBuf::from(content.trim());

    if !path.exists() {
        eyre::bail!(
            "Configured client launcher does not exist: {}. Use `sfm client set-launcher <path>` to update it.",
            path.display()
        );
    }

    Ok(path)
}

pub(super) fn get_instances_dir_path(app_home: &AppHome) -> eyre::Result<PathBuf> {
    let instances_dir_file = app_home.file_path(CLIENT_INSTANCES_DIR_FILE);
    if !instances_dir_file.exists() {
        eyre::bail!(
            "Client instances directory not set. Use `sfm client set-instances-dir <path>` first."
        );
    }

    let content = read_to_string(&instances_dir_file).wrap_err_with(|| {
        format!(
            "Failed to read instances directory file: {}",
            instances_dir_file.display()
        )
    })?;
    let path = PathBuf::from(content.trim());

    if !path.exists() {
        eyre::bail!(
            "Configured client instances directory does not exist: {}. Use `sfm client set-instances-dir <path>` to update it.",
            path.display()
        );
    }

    if !path.is_dir() {
        eyre::bail!(
            "Configured client instances path is not a directory: {}",
            path.display()
        );
    }

    Ok(path)
}

fn apply_target_filter(
    targets: &mut Vec<ClientTarget>,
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

fn load_targets(file_name: &str, app_home: &AppHome) -> eyre::Result<Vec<ClientTarget>> {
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
        out.push(ClientTarget {
            path: PathBuf::from(path_text),
            mc_version: mc_version.to_string(),
        });
    }

    Ok(out)
}

fn save_targets(file_name: &str, targets: &[ClientTarget], app_home: &AppHome) -> eyre::Result<()> {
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
    use super::*;

    #[test]
    fn tracked_clients_use_the_supplied_app_home() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let first = AppHome(temporary.path().join("first-home"));
        let second = AppHome(temporary.path().join("second-home"));
        let first_target = temporary.path().join("first-instance");
        let second_target = temporary.path().join("second-instance");
        save_client_targets(
            &[ClientTarget {
                path: first_target.clone(),
                mc_version: "1.19.2".to_owned(),
            }],
            &first,
        )?;
        assert!(load_client_targets(&second)?.is_empty());
        save_client_targets(
            &[ClientTarget {
                path: second_target.clone(),
                mc_version: "1.20.1".to_owned(),
            }],
            &second,
        )?;
        let first_targets = load_client_targets(&first)?;
        let second_targets = load_client_targets(&second)?;
        assert_eq!(first_targets.len(), 1);
        assert_eq!(first_targets[0].path, first_target);
        assert_eq!(first_targets[0].mc_version, "1.19.2");
        assert_eq!(second_targets.len(), 1);
        assert_eq!(second_targets[0].path, second_target);
        assert_eq!(second_targets[0].mc_version, "1.20.1");
        Ok(())
    }
}
