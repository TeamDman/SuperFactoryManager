use super::DependencySourceSelection;
use super::DependencySourceSelectionArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use crate::cli::dependency_source_recommendation::SourceAcquisitionRecommendation;
use facet::Facet;
use figue as args;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_build::dependency_sources::DependencySourceProviderSelector;
use sfm_build::dependency_sources::SearchableSourceRoot;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::dependency_sources::SourceProviderSelection;
use sfm_build::dependency_sources::preflight_sources;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stderr_line;
use sfm_core::terminal_output::stdout_line;
use std::path::Path;
use std::process::Command;

#[derive(Facet, Debug)]
pub struct DependencySourceSearchArgs {
    /// Ripgrep pattern to search for in acquired source roots.
    #[facet(args::positional)]
    pub pattern: String,
    /// Dependency ID to search. Repeat to search more than one dependency.
    #[facet(default, args::named)]
    pub dependency: Vec<String>,
    /// Restrict search to a built-in provider kind.
    #[facet(default, args::named)]
    pub provider: Option<DependencySourceProviderSelector>,
    /// Restrict search to one stable provider ID.
    #[facet(default, args::named)]
    pub provider_id: Option<String>,
    /// Fail without searching if any selected source root is unavailable.
    #[facet(default = false, args::named)]
    pub require_complete: bool,
    #[facet(default, flatten)]
    pub selection: DependencySourceSelectionArgs,
}

impl DependencySourceSearchArgs {
    pub(super) fn invoke(
        self,
        cancellation_token: &CancellationToken,
        workspace: &DependencySourceWorkspace<'_>,
        selection: &DependencySourceSelection,
        cache_home: &CacheHome,
        app_home: &AppHome,
        cache_override: Option<&Path>,
    ) -> eyre::Result<()> {
        cancellation_token.bail_if_cancelled()?;
        if self.provider.is_some() && self.provider_id.is_some() {
            eyre::bail!("Use either --provider or --provider-id, not both.");
        }
        let inventory = workspace.load_inventory(cache_home, app_home)?;
        let preflight = preflight(
            &inventory,
            &self.dependency,
            self.provider,
            self.provider_id.as_deref(),
        )?;
        if !preflight.missing.is_empty() {
            warn_incomplete_sources(
                &preflight,
                selection,
                self.provider,
                self.provider_id.as_deref(),
                cache_override,
            )?;
            require_complete_sources(&preflight, self.require_complete)?;
        }
        for root in &preflight.roots {
            cancellation_token.bail_if_cancelled()?;
            run_ripgrep(&self.pattern, root)?;
        }
        Ok(())
    }
}

fn warn_incomplete_sources(
    preflight: &SearchPreflight,
    selection: &DependencySourceSelection,
    provider: Option<DependencySourceProviderSelector>,
    provider_id: Option<&str>,
    cache_override: Option<&Path>,
) -> eyre::Result<()> {
    for line in incomplete_source_warning_lines(
        preflight,
        selection,
        provider,
        provider_id,
        cache_override,
    )? {
        stderr_line(line)?;
    }
    Ok(())
}

fn incomplete_source_warning_lines(
    preflight: &SearchPreflight,
    selection: &DependencySourceSelection,
    provider: Option<DependencySourceProviderSelector>,
    provider_id: Option<&str>,
    cache_override: Option<&Path>,
) -> eyre::Result<Vec<String>> {
    if preflight.missing.is_empty() {
        return Ok(Vec::new());
    }
    let mut lines =
        vec!["Warning: source search results are incomplete. Missing source roots:".to_owned()];
    let filter = SourceProviderFilter::new(provider, provider_id.map(ToOwned::to_owned))?;
    let recommend_all = preflight.all_dependencies_selected
        && preflight.roots.is_empty()
        && preflight.missing.iter().all(|missing| missing.acquirable);
    for missing in &preflight.missing {
        lines.push(format!("  - {} ({})", missing.identity, missing.reason));
        if missing.acquirable && !recommend_all {
            lines.push(format!(
                "    Acquire with: {}",
                SourceAcquisitionRecommendation::target(
                    &missing.target,
                    selection.clone(),
                    filter.clone(),
                )
                .with_cache_root(cache_override)
                .render()?
            ));
        }
    }
    if recommend_all {
        lines.push(format!(
            "Acquire all with: {}",
            SourceAcquisitionRecommendation::all(selection.clone(), filter)
                .with_cache_root(cache_override)
                .render()?
        ));
    }
    Ok(lines)
}

fn require_complete_sources(
    preflight: &SearchPreflight,
    require_complete: bool,
) -> eyre::Result<()> {
    if require_complete && !preflight.missing.is_empty() {
        eyre::bail!(
            "Source search requires complete sources; acquire the missing roots before searching."
        );
    }
    Ok(())
}

type SearchPreflight = SourcePreflight;
type SearchRoot = SearchableSourceRoot;

fn preflight(
    inventory: &DependencyInventory,
    dependency_filters: &[String],
    provider: Option<DependencySourceProviderSelector>,
    provider_id_filter: Option<&str>,
) -> eyre::Result<SearchPreflight> {
    preflight_sources(
        inventory,
        dependency_filters,
        &SourceProviderFilter::new(provider, provider_id_filter.map(ToOwned::to_owned))?,
        SourceProviderSelection::AllMatching,
    )
}

fn run_ripgrep(pattern: &str, root: &SearchRoot) -> eyre::Result<()> {
    let Some(output) = ripgrep_output(pattern, &root.root)? else {
        return Ok(());
    };
    for line in output.lines() {
        let path = line
            .strip_prefix("./")
            .or_else(|| line.strip_prefix(".\\"))
            .unwrap_or(line);
        stdout_line(format!("{}/{}/{}", root.identity, root.provider_id, path))?;
    }
    Ok(())
}

fn ripgrep_output(pattern: &str, root: &Path) -> eyre::Result<Option<String>> {
    let output = Command::new("rg")
        .args([
            "--line-number",
            "--column",
            "--with-filename",
            "--color=never",
            "--",
        ])
        .arg(pattern)
        .arg(".")
        .current_dir(root)
        .output()
        .map_err(|error| eyre::eyre!("Failed to start ripgrep for {}: {error}", root.display()))?;
    match output.status.code() {
        Some(0) => Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned())),
        Some(1) => Ok(None),
        _ => {
            eyre::bail!(
                "ripgrep failed for {}: {}",
                root.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gix::objs::Tree;
    use gix::objs::tree::Entry as TreeEntry;
    use gix::objs::tree::EntryKind;
    use sfm_build::branch_selector::BranchSelector;
    use sfm_build::dependency_sources::UnavailableSource as MissingSource;
    use sfm_build::source_git::acquire_locked_git_sources;
    use sfm_core::branch_targets::BranchName;
    use sfm_core::branch_targets::WorktreePath;
    use sfm_core::branch_targets::WorktreeTarget;
    use sfm_lockfile::toolchain_lockfile_schema::read_current;
    use sfm_lockfile::toolchain_lockfile_schema::version::v3::GitSourceDeclarationV3;
    use sfm_lockfile::toolchain_lockfile_schema::version::v3::GitSourceDerivedChecksV3;
    use sfm_lockfile::toolchain_lockfile_schema::version::v3::GitSourceProviderV3;
    use sfm_lockfile::toolchain_lockfile_schema::version::v3::SourceProviderV3;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn preflight_uses_only_acquired_matching_roots_without_writing_cache() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let mut inventory = fixture(CacheHome(cache.path().to_path_buf()));
        let provider = add_git_provider(&mut inventory);
        let root = inventory
            .local_path(&provider.derived_checks.tree_cache_path)
            .expect("checked fixture inventory")
            .join("src/main/java");
        materialize_verified_git_provider(&mut inventory);
        let before = directory_entries(cache.path());

        let preflight = preflight(
            &inventory,
            &["cc-tweaked".to_owned()],
            Some(DependencySourceProviderSelector::Git),
            None,
        )
        .expect("preflight succeeds");

        assert_eq!(preflight.missing, []);
        assert_eq!(preflight.roots.len(), 1);
        assert_eq!(preflight.roots[0].identity, "cc-tweaked/main");
        assert_eq!(preflight.roots[0].provider_id, "upstream");
        assert_eq!(preflight.roots[0].root, root);
        assert_eq!(directory_entries(cache.path()), before);
    }

    #[test]
    fn preflight_reports_missing_selected_roots() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let mut inventory = fixture(CacheHome(cache.path().to_path_buf()));
        add_git_provider(&mut inventory);

        let preflight = preflight(
            &inventory,
            &["cc-tweaked".to_owned()],
            Some(DependencySourceProviderSelector::Git),
            None,
        )
        .expect("preflight succeeds");

        assert_eq!(preflight.roots.len(), 0);
        assert_eq!(preflight.missing.len(), 1);
        assert_eq!(preflight.missing[0].identity, "cc-tweaked/main/upstream");
        assert_eq!(preflight.missing[0].reason, "missing");
    }

    #[test]
    fn provider_filter_skips_components_without_that_provider() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let mut inventory = fixture(CacheHome(cache.path().to_path_buf()));
        add_git_provider(&mut inventory);
        materialize_verified_git_provider(&mut inventory);
        let dependency = inventory
            .lockfile
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture");
        let mut api = dependency.components[0].clone();
        api.id = "api".to_owned();
        api.source_providers.clear();
        dependency.components.push(api);

        let preflight = preflight(
            &inventory,
            &["cc-tweaked".to_owned()],
            Some(DependencySourceProviderSelector::Git),
            None,
        )
        .expect("preflight succeeds");

        assert_eq!(preflight.roots.len(), 1);
        assert_eq!(preflight.missing.len(), 0);
    }

    #[test]
    fn preflight_rejects_unknown_dependency_before_search() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let inventory = fixture(CacheHome(cache.path().to_path_buf()));

        let error = preflight(&inventory, &["missing".to_owned()], None, None)
            .expect_err("unknown dependency should fail before search");

        assert!(error.to_string().contains("Unknown dependency 'missing'"));
    }

    #[test]
    fn incomplete_warning_recommends_all_when_every_selected_root_is_missing() {
        let preflight = SearchPreflight {
            all_dependencies_selected: true,
            components: Vec::new(),
            roots: Vec::new(),
            missing: vec![
                MissingSource {
                    target: "cc-tweaked/main".to_owned(),
                    identity: "cc-tweaked/main/maven-sources".to_owned(),
                    reason: "missing".to_owned(),
                    acquirable: true,
                },
                MissingSource {
                    target: "minecraft/main".to_owned(),
                    identity: "minecraft/main/platform".to_owned(),
                    reason: "stale".to_owned(),
                    acquirable: true,
                },
            ],
        };

        let lines = incomplete_source_warning_lines(
            &preflight,
            &DependencySourceSelection::Branch(BranchSelector("1.19.2".to_owned())),
            None,
            None,
            None,
        )
        .expect("warning rendering");
        assert_eq!(
            lines[0],
            "Warning: source search results are incomplete. Missing source roots:"
        );
        assert_eq!(lines[1], "  - cc-tweaked/main/maven-sources (missing)");
        assert_eq!(lines[2], "  - minecraft/main/platform (stale)");
        assert!(
            lines[3].ends_with("dependency source acquire --all --provider any --branch 1.19.2")
        );
    }

    #[test]
    fn filtered_warning_recommends_only_the_selected_target() {
        let preflight = SearchPreflight {
            all_dependencies_selected: false,
            components: Vec::new(),
            roots: Vec::new(),
            missing: vec![MissingSource {
                target: "cc-tweaked/main".to_owned(),
                identity: "cc-tweaked/main/maven-sources".to_owned(),
                reason: "missing".to_owned(),
                acquirable: true,
            }],
        };

        let lines = incomplete_source_warning_lines(
            &preflight,
            &DependencySourceSelection::Branch(BranchSelector("1.19.2".to_owned())),
            None,
            None,
            None,
        )
        .expect("warning rendering");

        assert!(
            lines[2].contains(
                "dependency source acquire --provider any --branch 1.19.2 cc-tweaked/main"
            )
        );
        assert!(!lines[2].contains("--all"));
    }

    #[test]
    fn incomplete_warnings_preserve_project_and_projection_arguments() {
        let preflight = SearchPreflight {
            all_dependencies_selected: true,
            components: Vec::new(),
            roots: Vec::new(),
            missing: vec![MissingSource {
                target: "cc-tweaked/main".to_owned(),
                identity: "cc-tweaked/main/maven-sources".to_owned(),
                reason: "missing".to_owned(),
                acquirable: true,
            }],
        };
        let cases = [
            (
                DependencySourceSelection::ProjectRoot("project".into()),
                "--project-root project",
            ),
            (
                DependencySourceSelection::Projection {
                    key: "sfm-dev/mc-1.19.2".to_owned(),
                    repo_root: None,
                },
                "--projection sfm-dev/mc-1.19.2",
            ),
            (
                DependencySourceSelection::Projection {
                    key: "sfm-dev/mc-1.19.2".to_owned(),
                    repo_root: Some("checkout".into()),
                },
                "--projection sfm-dev/mc-1.19.2 --repo-root checkout",
            ),
        ];

        for (selection, expected_flags) in cases {
            let lines = incomplete_source_warning_lines(
                &preflight,
                &selection,
                None,
                None,
                Some(Path::new("cache")),
            )
            .expect("warning rendering");
            let recommendation = &lines[2];
            assert!(recommendation.contains("dependency source --cache-root cache acquire"));
            assert!(recommendation.ends_with(&format!("--all --provider any {expected_flags}")));
        }
    }

    #[test]
    fn require_complete_fails_before_ripgrep_when_sources_are_missing() {
        let preflight = SearchPreflight {
            all_dependencies_selected: false,
            components: Vec::new(),
            roots: vec![SearchRoot {
                identity: "cc-tweaked/main".to_owned(),
                provider_id: "maven-sources".to_owned(),
                root: PathBuf::from("not-used"),
            }],
            missing: vec![MissingSource {
                target: "minecraft/main".to_owned(),
                identity: "minecraft/main/platform".to_owned(),
                reason: "missing".to_owned(),
                acquirable: true,
            }],
        };

        let error = require_complete_sources(&preflight, true)
            .expect_err("incomplete search should fail before invoking ripgrep");

        assert!(error.to_string().contains("requires complete sources"));
    }

    #[test]
    fn ripgrep_reports_matches_and_normal_no_match_without_mutation() {
        let directory = tempfile::tempdir().expect("temporary source root");
        let source = directory.path().join("Example.java");
        fs::write(&source, "interface IPeripheralProvider {}\n").expect("source file");
        let before = directory_entries(directory.path());

        let matches = ripgrep_output("IPeripheralProvider", directory.path())
            .expect("matching ripgrep invocation")
            .expect("expected source match");
        let no_match = ripgrep_output("AbsentSourceType", directory.path())
            .expect("no-match ripgrep invocation");

        assert!(matches.contains("Example.java:1:"));
        assert_eq!(no_match, None);
        assert_eq!(directory_entries(directory.path()), before);
    }

    fn add_git_provider(inventory: &mut DependencyInventory) -> GitSourceProviderV3 {
        let dependency = inventory
            .lockfile
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture");
        let component = dependency
            .components
            .iter_mut()
            .find(|component| component.id == "main")
            .expect("CC:Tweaked main component");
        component.source_providers.clear();
        let provider = GitSourceProviderV3 {
            id: "upstream".to_owned(),
            declaration: GitSourceDeclarationV3 {
                remote_url: "https://example.invalid/upstream.git".to_owned(),
                requested_revision: "v1".to_owned(),
                roots: vec!["src/main/java".to_owned()],
            },
            derived_checks: GitSourceDerivedChecksV3 {
                commit: "0123456789abcdef".to_owned(),
                repository_cache_path: PathBuf::from(
                    "$sfm-cache/sources/git/repositories/test.git",
                ),
                tree_cache_path: PathBuf::from("$sfm-cache/sources/git/trees/test/revision"),
            },
        };
        component
            .source_providers
            .push(SourceProviderV3::Git(provider.clone()));
        provider
    }

    fn materialize_verified_git_provider(inventory: &mut DependencyInventory) {
        let dependency = inventory
            .lockfile
            .dependencies
            .iter()
            .find(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture");
        let component = dependency
            .components
            .iter()
            .find(|component| component.id == "main")
            .expect("main component");
        let SourceProviderV3::Git(provider) = &component.source_providers[0] else {
            panic!("expected Git fixture provider");
        };
        let repository_path = inventory
            .local_path(&provider.derived_checks.repository_cache_path)
            .expect("checked fixture inventory");
        fs::create_dir_all(repository_path.parent().expect("repository parent"))
            .expect("repository parent");
        let repository = gix::init_bare(&repository_path).expect("bare source repository");
        let blob = repository
            .write_blob(b"class Example {}\n")
            .expect("source blob")
            .detach();
        let mut child = blob;
        for (name, kind) in [
            ("Example.java", EntryKind::Blob),
            ("java", EntryKind::Tree),
            ("main", EntryKind::Tree),
            ("src", EntryKind::Tree),
        ] {
            child = repository
                .write_object(Tree {
                    entries: vec![TreeEntry {
                        mode: kind.into(),
                        filename: name.into(),
                        oid: child,
                    }],
                })
                .expect("source tree")
                .detach();
        }
        let commit_bytes = format!(
            "tree {child}\nauthor Test <test@example.invalid> 1 +0000\ncommitter Test <test@example.invalid> 1 +0000\n\nsource\n"
        );
        let commit = repository
            .write_object(
                gix::objs::CommitRef::from_bytes(commit_bytes.as_bytes(), repository.object_hash())
                    .expect("commit ref"),
            )
            .expect("source commit")
            .detach()
            .to_string();
        let dependency = inventory
            .lockfile
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture");
        let component = dependency
            .components
            .iter_mut()
            .find(|component| component.id == "main")
            .expect("main component");
        let SourceProviderV3::Git(provider) = &mut component.source_providers[0] else {
            panic!("expected Git fixture provider");
        };
        provider.derived_checks.commit = commit;
        let provider = provider.clone();
        acquire_locked_git_sources(inventory, &provider, &CancellationToken::new())
            .expect("verified source tree");
    }

    fn fixture(cache_home: CacheHome) -> DependencyInventory {
        let input = include_str!("../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        DependencyInventory {
            target: WorktreeTarget {
                branch: BranchName::from("1.19.2"),
                worktree_path: WorktreePath::from(PathBuf::from("fixture")),
                core: true,
                mc_version: None,
            },
            lockfile_path: PathBuf::from("fixture/sfm-toolchain.lock.json"),
            cache_home,
            original_input: input.to_owned(),
            lockfile: read_current(input).expect("v3 fixture"),
        }
    }

    fn directory_entries(root: &Path) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        collect_entries(root, root, &mut paths);
        paths.sort();
        paths
    }

    fn collect_entries(root: &Path, directory: &Path, entries: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory).expect("read cache directory") {
            let path = entry.expect("cache entry").path();
            entries.push(
                path.strip_prefix(root)
                    .expect("relative entry")
                    .to_path_buf(),
            );
            if path.is_dir() {
                collect_entries(root, &path, entries);
            }
        }
    }
}
