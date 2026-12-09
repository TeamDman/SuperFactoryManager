use super::dependency_context::load_inventory;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_build::dependency_inventory::kind_label;
use sfm_build::dependency_inventory::resolved_version;
use sfm_build::dependency_inventory::role_label;
use sfm_build::dependency_inventory::scope_label;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;
use sfm_lockfile::toolchain_lockfile_schema::version::v3::DependencyKindV3;
use sfm_lockfile::toolchain_lockfile_schema::version::v3::DependencyV3;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct DependencyListArgs {
    /// Catalog projection key to inspect (e.g. `sfm-4.35.0/mc-1.21.1`).
    #[facet(default, args::named)]
    pub projection: Option<String>,
    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Branch selector to inspect. Must match exactly one worktree.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,
}

impl DependencyListArgs {
    /// # Errors
    ///
    /// Returns an error when target resolution, lockfile loading, or output fails.
    pub fn invoke(
        self,
        _cancellation_token: CancellationToken,
        invocation_dir: &Path,
        cache_home: &CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        let inventory = load_inventory(selection, invocation_dir, cache_home, app_home)?;
        for line in format_inventory(&inventory)?.lines() {
            stdout_line(line)?;
        }
        Ok(())
    }
}

fn format_inventory(inventory: &DependencyInventory) -> eyre::Result<String> {
    let mut dependencies: Vec<_> = inventory.dependencies().collect();
    dependencies.sort_by(|left, right| {
        kind_order(left.kind)
            .cmp(&kind_order(right.kind))
            .then_with(|| left.id.cmp(&right.id))
    });
    let mut output = format!(
        "Dependencies for {}\nLockfile: {}\nID | KIND | ROLE | VERSION | SCOPES | BINARY | SOURCES\n",
        inventory.target.branch,
        inventory.lockfile_path.display()
    );
    for dependency in dependencies {
        output.push_str(&format_dependency_row(inventory, dependency)?);
        output.push('\n');
    }
    Ok(output)
}

fn format_dependency_row(
    inventory: &DependencyInventory,
    dependency: &DependencyV3,
) -> eyre::Result<String> {
    let versions = dependency
        .components
        .iter()
        .map(|component| {
            if dependency.components.len() == 1 {
                resolved_version(component)
            } else {
                format!("{}={}", component.id, resolved_version(component))
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    let scopes = dependency
        .components
        .iter()
        .map(|component| {
            let labels = component
                .declaration
                .scopes
                .iter()
                .copied()
                .map(scope_label)
                .collect::<Vec<_>>()
                .join(",");
            if dependency.components.len() == 1 {
                labels
            } else {
                format!("{}=[{}]", component.id, labels)
            }
        })
        .collect::<Vec<_>>()
        .join(";");
    let binary_statuses = dependency
        .components
        .iter()
        .map(|component| inventory.binary_status(component))
        .collect::<eyre::Result<Vec<_>>>()?;
    let binary = if binary_statuses
        .iter()
        .all(|status| status.label() == "acquired")
    {
        "acquired"
    } else if binary_statuses
        .iter()
        .any(|status| status.label() == "stale")
    {
        "stale"
    } else {
        "missing"
    };
    let source_labels = dependency
        .components
        .iter()
        .map(|component| Ok(inventory.source_status(component)?.label()))
        .collect::<eyre::Result<Vec<_>>>()?;
    let first_source = source_labels
        .first()
        .ok_or_else(|| eyre::eyre!("Dependency `{}` has no components", dependency.id))?;
    let sources = if source_labels.iter().all(|label| label == first_source) {
        (*first_source).to_owned()
    } else {
        source_labels.join(",")
    };
    Ok(format!(
        "{} | {} | {} | {} | {} | {} | {}",
        dependency.id,
        kind_label(dependency.kind),
        role_label(dependency.role),
        versions,
        scopes,
        binary,
        sources
    ))
}

const fn kind_order(kind: DependencyKindV3) -> u8 {
    match kind {
        DependencyKindV3::Minecraft => 0,
        DependencyKindV3::Loader => 1,
        DependencyKindV3::Mod => 2,
        DependencyKindV3::Library => 3,
        DependencyKindV3::Tool => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::format_inventory;
    use sfm_build::dependency_inventory::DependencyInventory;
    use sfm_core::branch_targets::BranchName;
    use sfm_core::branch_targets::WorktreePath;
    use sfm_core::branch_targets::WorktreeTarget;
    use sfm_core::paths::CacheHome;
    use sfm_lockfile::toolchain_lockfile_schema::read_current;
    use std::path::PathBuf;

    #[test]
    fn list_is_deterministic_and_contains_one_cc_tweaked_row() {
        let inventory = fixture();
        let first = format_inventory(&inventory).expect("inventory report");
        let second = format_inventory(&inventory).expect("inventory report");

        assert_eq!(first, second);
        assert!(first.starts_with("Dependencies for 1.19.2\nLockfile:"));
        assert_eq!(
            first
                .lines()
                .filter(|line| line.starts_with("cc-tweaked |"))
                .count(),
            1
        );
        assert!(first.contains("cc-tweaked | mod | integration | 1.101.3"));
        assert!(first.contains("gametest-compile"));
        assert!(
            first
                .lines()
                .nth(3)
                .is_some_and(|line| line.starts_with("minecraft |"))
        );
    }

    #[test]
    fn loads_inventory_from_catalog_projection_without_legacy_worktree() -> eyre::Result<()> {
        use super::load_inventory;
        use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
        use sfm_core::paths::AppHome;
        use sfm_projection::core_catalog::write_project_catalog_fixture;
        use std::fs;

        let dir = tempfile::tempdir()?;
        let checkout = dir.path().join("checkout");
        let project = write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.19.2", "1.19.2")?;
        fs::write(
            project.join("sfm-toolchain.lock.json"),
            include_str!("../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"),
        )?;
        let cache_home = CacheHome(dir.path().join("cache"));
        let app_home = AppHome(dir.path().join("unconfigured-app-home"));
        let selection = WorkspaceTargetSelection::from_cli(
            None,
            Some("sfm-4.35.0/mc-1.19.2".to_owned()),
            Some(PathBuf::from("checkout")),
        )?;
        let inventory = load_inventory(selection, dir.path(), &cache_home, &app_home)?;
        let output = format_inventory(&inventory)?;
        assert!(output.starts_with("Dependencies for project:sfm-4.35.0/mc-1.19.2\n"));
        assert!(output.contains("cc-tweaked | mod | integration | 1.101.3"));
        Ok(())
    }

    fn fixture() -> DependencyInventory {
        let input = include_str!("../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        DependencyInventory {
            target: WorktreeTarget {
                branch: BranchName::from("1.19.2"),
                worktree_path: WorktreePath::from(PathBuf::from("fixture")),
                core: true,
                mc_version: None,
            },
            lockfile_path: PathBuf::from("fixture/sfm-toolchain.lock.json"),
            cache_home: CacheHome(PathBuf::from("fixture/empty-cache")),
            original_input: input.to_owned(),
            lockfile: read_current(input).expect("v3 fixture"),
        }
    }
}
