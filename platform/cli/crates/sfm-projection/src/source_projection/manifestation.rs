//! File-scoped, invocation-shared rendering. No historical sources or output writes.

use super::core_catalog::CoreCatalog;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreInputSnapshot;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::authored_input_path;
use super::core_inputs::discover_core_source_files;
use super::core_inputs::render_snapshot_output_bytes;
use super::core_inputs::validate_collected_project;
use super::projection_definitions::ProjectionDefinitions;
use super::projection_name::ProjectionName;
use super::sync::ProjectedArtifact;
use crate::cancellation::CancellationToken;
use crate::duration_watchdog::DurationWatchdogGuard;
use crate::duration_watchdog::expected_duration_for_phase;
use crate::git_read::working_tree_status_interruptible;
use eyre::Result;
use eyre::ensure;
use gix::status::UntrackedFiles;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fs::create_dir_all;
use std::fs::remove_file;
use std::io::Write as _;
use std::iter;
use std::path::Path;
use std::path::PathBuf;
use std::result::Result as StdResult;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Default, facet::Facet)]
pub struct ManifestReport {
    pub projections: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub unchanged: usize,
    pub writes_performed: bool,
}

type OutputChange<'a> = (PathBuf, String, Option<&'a [u8]>);

struct ProjectionChanges<'a> {
    unchanged: usize,
    changed: Vec<String>,
    removed: Vec<String>,
    writes: Vec<OutputChange<'a>>,
}

fn inspect_projection<'a>(
    repo: &Path,
    projection: &'a RenderedProjection,
) -> Result<ProjectionChanges<'a>> {
    super::sync::inspect_root(&projection.root)?;
    super::sync::validate_catalog_artifacts(&projection.artifacts)?;
    let mut checked_parents = HashSet::new();
    for relative in projection.artifacts.keys().chain(projection.removed.iter()) {
        if let Some((parent, _)) = relative.rsplit_once('/')
            && checked_parents.insert(parent)
        {
            super::sync::inspect_output_parents(&projection.root, relative)?;
        }
    }
    for relative in &projection.removed {
        super::sync::validate_catalog_output(relative)?;
        ensure!(
            !projection.artifacts.contains_key(relative),
            "output is both selected and excluded: {relative}"
        );
    }
    let artifact_items: Vec<(&String, &ProjectedArtifact)> = projection.artifacts.iter().collect();
    let compared = artifact_items
        .par_iter()
        .map(
            |(relative, artifact)| -> Result<Option<(PathBuf, String, &[u8])>> {
                let destination = projection.root.join(relative);
                let old = super::sync::read_regular_file_if_present(&destination)?;
                if old.as_deref() == Some(artifact.output_bytes.as_slice()) {
                    return Ok(None);
                }
                let path = destination
                    .strip_prefix(repo)?
                    .to_str()
                    .ok_or_else(|| eyre::eyre!("non-UTF8 output"))?
                    .replace('\\', "/");
                Ok(Some((destination, path, artifact.output_bytes.as_slice())))
            },
        )
        .collect::<Result<Vec<_>>>()?;
    let mut unchanged = 0usize;
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    let mut writes = Vec::new();
    for item in compared {
        if let Some((destination, path, bytes)) = item {
            changed.push(path.clone());
            writes.push((destination, path, Some(bytes)));
        } else {
            unchanged += 1;
        }
    }
    for relative in &projection.removed {
        let destination = projection.root.join(relative);
        if super::sync::read_regular_file_if_present(&destination)?.is_some() {
            let path = destination
                .strip_prefix(repo)?
                .to_str()
                .ok_or_else(|| eyre::eyre!("non-UTF8 output"))?
                .replace('\\', "/");
            removed.push(path.clone());
            writes.push((destination, path, None));
        }
    }
    Ok(ProjectionChanges {
        unchanged,
        changed,
        removed,
        writes,
    })
}

/// Apply only the rendered selection. Git is the contributor-edit authority;
/// ignored disposable outputs are not considered tracked contributor changes.
#[cfg(any(test, feature = "test-fixtures"))]
///
/// # Errors
/// Fails if the projection cannot be validated or the manifest cannot be written.
pub fn manifest_selected(
    repo: &Path,
    projections: &[RenderedProjection],
    allow_dirty: &Option<Option<String>>,
    dry_run: bool,
) -> Result<ManifestReport> {
    manifest_with_inventory(repo, projections, allow_dirty, dry_run, None)
}

///
/// # Errors
/// Fails if the projection cannot be validated or the manifest cannot be written.
pub fn manifest_with_inventory(
    repo: &Path,
    projections: &[RenderedProjection],
    allow_dirty: &Option<Option<String>>,
    dry_run: bool,
    _inventory: Option<&CoreFileInventory>,
) -> Result<ManifestReport> {
    let _watchdog = DurationWatchdogGuard::start(
        "source project manifest write",
        expected_duration_for_phase("manifest"),
    );
    if let Some(Some(selector)) = allow_dirty {
        ProjectionName::validate(selector)?;
    }
    let per_projection = projections
        .par_iter()
        .map(|projection| inspect_projection(repo, projection))
        .collect::<Result<Vec<_>>>()?;

    let mut report = ManifestReport::default();
    let mut changes = Vec::new();
    for (projection, changes_for_projection) in projections.iter().zip(per_projection) {
        report.projections.push(projection.key.clone());
        report.unchanged += changes_for_projection.unchanged;
        report.changed.extend(changes_for_projection.changed);
        report.removed.extend(changes_for_projection.removed);
        changes.extend(changes_for_projection.writes);
    }
    if changes.is_empty() {
        return Ok(report);
    }
    let roots = projections
        .iter()
        .map(|projection| {
            projection
                .root
                .strip_prefix(repo)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .collect::<StdResult<Vec<_>, _>>()?;
    let dirty = dirty_paths(repo, &roots)?;
    for (_, path, _) in &changes {
        ensure!(
            !dirty.contains(path) || permits_dirty(allow_dirty, path),
            "dirty projection output `{path}`; use --allow-dirty with an explicit optional path to overwrite"
        );
    }
    if dry_run {
        return Ok(report);
    }
    let mut created_parents = HashSet::new();
    for (destination, _, bytes) in changes {
        let parent = destination
            .parent()
            .ok_or_else(|| eyre::eyre!("output lacks parent"))?;
        if created_parents.insert(parent.to_path_buf()) {
            create_dir_all(parent)?;
        }
        if let Some(bytes) = bytes {
            let mut staged = tempfile::NamedTempFile::new_in(parent)?;
            staged.write_all(bytes)?;
            staged.persist(&destination).map_err(|error| error.error)?;
        } else {
            remove_file(&destination)?;
        }
    }
    report.writes_performed = true;
    Ok(report)
}

#[expect(
    clippy::option_option,
    clippy::ref_option,
    reason = "Borrow the CLI's absent/bare/scoped override without changing its three-state contract"
)]
fn permits_dirty(allow: &Option<Option<String>>, path: &str) -> bool {
    match allow {
        None => false,
        Some(None) => true,
        Some(Some(selector)) => {
            path == selector
                || path
                    .strip_prefix(selector)
                    .is_some_and(|tail| tail.starts_with('/'))
        }
    }
}

fn dirty_paths(repo: &Path, roots: &[String]) -> Result<BTreeSet<String>> {
    let repository =
        super::named_root::policy_repository(&super::checked_path::checked_directory(repo)?)?;
    let changes = working_tree_status_interruptible(
        &repository,
        UntrackedFiles::Files,
        roots,
        &Arc::new(AtomicBool::new(false)),
        usize::MAX,
        usize::MAX,
        false,
    )?;
    let mut paths = BTreeSet::new();
    for change in changes {
        for path in iter::once(change.path).chain(change.previous_path) {
            paths.insert(
                path.utf8
                    .ok_or_else(|| eyre::eyre!("projection Git status path is not UTF-8"))?,
            );
        }
    }
    Ok(paths)
}

pub struct RenderedProjection {
    pub key: String,
    pub root: PathBuf,
    pub artifacts: BTreeMap<String, ProjectedArtifact>,
    pub removed: BTreeSet<String>,
}

///
/// # Errors
/// Fails if the output path is unsafe or the file cannot be read.
pub fn read_output(root: &Path, output: &str) -> Result<Option<Vec<u8>>> {
    ProjectionName::validate(output)?;
    super::sync::inspect_output_parents(root, output)?;
    super::sync::read_regular_file_if_present(&root.join(output))
}

/// Render one output for read-only tracing, resolving its input through current
/// membership rules. No unselected source bodies or generated files are read.
///
/// # Errors
/// Fails if the selected output cannot be rendered.
pub fn render_output(loaded: &CoreCatalog, key: &str, output: &str) -> Result<ProjectedArtifact> {
    ProjectionName::validate(output)?;
    let metadata = CoreProjectInputs::for_catalog(loaded)?;
    let core = loaded.repo_root.join(CORE_ROOT);
    let context = loaded.context(key)?;
    let inventory = discover_core_source_files(&core)?;
    let mut snapshot = CoreInputSnapshot::default();
    let mut selection = metadata
        .validated_selector(&loaded.feature_registry, &inventory)?
        .select(&context)?;
    selection.inputs.retain(|path, _| path == output);
    let input = selection
        .inputs
        .get(output)
        .ok_or_else(|| eyre::eyre!("output is not selected by this projection: {output}"))?;
    super::core_inputs::render_core_input(
        output,
        input,
        snapshot.read(&core, &input.input)?,
        &context,
    )
}

/// Select exact keys or all (`*`/empty); source paths are relative to the core.
/// Parse configuration once and retain input bytes and compiled templates for
/// this invocation only. Targeted calls never render unrelated output bodies.
///
/// # Errors
/// Fails if any selected projection cannot be rendered.
pub fn render_selected(
    repo_root: &Path,
    invocation_dir: &Path,
    files: &[String],
    projections: &[String],
    cancellation: &CancellationToken,
) -> Result<(PathBuf, CoreFileInventory, Vec<RenderedProjection>)> {
    let _watchdog = DurationWatchdogGuard::start(
        "source project manifest render",
        expected_duration_for_phase("manifest"),
    );
    validate_selectors(files)?;
    validate_selectors(projections)?;
    let loaded = CoreCatalog::load(repo_root, invocation_dir)?;
    let metadata = CoreProjectInputs::for_catalog(&loaded)?;
    let core = loaded.repo_root.join(CORE_ROOT);
    let mut snapshot = CoreInputSnapshot::default();
    let inventory = if selects_all(files) {
        super::core_inputs::discover_inputs(&core, Some(&mut snapshot))?
    } else {
        discover_core_source_files(&core)?
    };
    let selector = metadata.validated_selector(&loaded.feature_registry, &inventory)?;
    let mut matched_files = BTreeSet::new();
    let mut matched_projections = BTreeSet::new();
    let mut planned = Vec::new();
    for key in loaded
        .catalog
        .0
        .keys()
        .filter(|key| matches_selector(projections, key))
    {
        cancellation.bail_if_cancelled()?;
        matched_projections.insert(key.clone());
        let context = loaded.context(key)?;
        let mut selection = selector.select(&context)?;
        let removed = selected_omissions(&selection, &inventory, files, &mut matched_files);
        selection
            .inputs
            .retain(|_, input| match_input(files, &input.input, &mut matched_files));
        snapshot.preload(&core, &selection)?;
        let root = loaded.repo_root.join(loaded.catalog.project_dir(key)?);
        planned.push((key.clone(), context, selection, removed, root));
    }
    require_projection_matches(projections, &matched_projections, &loaded.catalog)?;
    require_matches(files, &matched_files, "core input")?;
    let all_files = selects_all(files);
    let snapshot_files = &snapshot.files;
    let rendered = planned
        .into_par_iter()
        .map(
            |(key, context, selection, removed, root)| -> Result<RenderedProjection> {
                cancellation.bail_if_cancelled()?;
                let bindings = context.bindings()?;
                let mut artifacts = BTreeMap::new();
                for (output, input) in &selection.inputs {
                    cancellation.bail_if_cancelled()?;
                    let file = snapshot_files
                        .get(&input.input)
                        .ok_or_else(|| eyre::eyre!("preloaded input missing: {}", input.input))?;
                    let output_bytes =
                        render_snapshot_output_bytes(output, input, file, &bindings)?.into_owned();
                    artifacts.insert(
                        output.clone(),
                        ProjectedArtifact {
                            related_references: None,
                            source_path: authored_input_path(&input.input),
                            source_bytes: Vec::new(),
                            output_bytes,
                            overlay: None,
                        },
                    );
                }
                if all_files {
                    validate_collected_project(&artifacts, &selection, &context)?;
                }
                Ok(RenderedProjection {
                    key,
                    root,
                    artifacts,
                    removed,
                })
            },
        )
        .collect::<Result<Vec<_>>>()?;
    let selected = rendered
        .iter()
        .map(|projection| super::named_root::CatalogOutputs {
            key: &projection.key,
            artifacts: &projection.artifacts,
            omitted: &projection.removed,
        })
        .collect::<Vec<_>>();
    super::named_root::catalog_projection_roots(&loaded.repo_root, &loaded.catalog, &selected)?;
    Ok((loaded.repo_root.into(), inventory, rendered))
}

fn selected_omissions(
    selection: &super::core_inputs::CoreSelection,
    inventory: &CoreFileInventory,
    files: &[String],
    matched_files: &mut BTreeSet<String>,
) -> BTreeSet<String> {
    selection
        .omitted_paths
        .iter()
        .filter(|output| {
            let author = inventory.path_rule_owner(output).unwrap_or(output);
            match_input(files, author, matched_files)
        })
        .cloned()
        .collect()
}

fn match_input(files: &[String], input: &str, matched_files: &mut BTreeSet<String>) -> bool {
    if !matches_selector(files, input) {
        return false;
    }
    matched_files.insert(input.to_owned());
    true
}

fn selects_all(selectors: &[String]) -> bool {
    selectors.is_empty() || selectors.iter().any(|selector| selector == "*")
}

fn matches_selector(selectors: &[String], path: &str) -> bool {
    selects_all(selectors) || selectors.iter().any(|selector| selector == path)
}

fn validate_selectors(selectors: &[String]) -> Result<()> {
    for selector in selectors {
        if selector != "*" {
            ProjectionName::validate(selector)?;
        }
    }
    ensure!(
        !(selectors.len() > 1 && selects_all(selectors)),
        "* must be used alone"
    );
    Ok(())
}

fn require_projection_matches(
    selectors: &[String],
    matched: &BTreeSet<String>,
    catalog: &ProjectionDefinitions,
) -> Result<()> {
    for selector in selectors.iter().filter(|value| value.as_str() != "*") {
        ensure!(
            matched.contains(selector),
            "unknown or unselected projection: {selector}\n\nAvailable projections:\n{}",
            catalog.format_available()
        );
    }
    Ok(())
}

fn require_matches(selectors: &[String], matched: &BTreeSet<String>, kind: &str) -> Result<()> {
    for selector in selectors.iter().filter(|value| value.as_str() != "*") {
        ensure!(
            matched.contains(selector),
            "unknown or unselected {kind}: {selector}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::core_catalog::fixture_catalog_json;
    use super::super::core_catalog::write_project_catalog_fixture;
    use super::super::projection_definitions::CATALOG_PATH;
    use super::*;

    #[test]
    fn tracked_edits_and_exclusions_use_git_protection_while_ignored_outputs_refresh() {
        let repo = tempfile::tempdir().unwrap();
        crate::git_fixture::init(repo.path());
        let root = repo.path().join("output");
        std::fs::create_dir_all(root.join("src")).unwrap();
        let file = root.join("src/A.java");
        std::fs::write(&file, "baseline").unwrap();
        crate::git_fixture::stage(repo.path(), ".");
        crate::git_fixture::commit(repo.path(), "fixture");
        let mut projection = RenderedProjection {
            key: "example".into(),
            root: root.clone(),
            removed: BTreeSet::new(),
            artifacts: [(
                "src/A.java".into(),
                ProjectedArtifact {
                    related_references: None,
                    source_path: format!("{CORE_ROOT}/src/A.java"),
                    source_bytes: b"next".to_vec(),
                    output_bytes: b"next".to_vec(),
                    overlay: None,
                },
            )]
            .into(),
        };
        for staged in [false, true] {
            std::fs::write(&file, "edited").unwrap();
            if staged {
                crate::git_fixture::stage(repo.path(), "output/src/A.java");
            }
            for dry in [false, true] {
                assert!(
                    manifest_selected(repo.path(), std::slice::from_ref(&projection), &None, dry)
                        .is_err()
                );
                assert_eq!(std::fs::read(&file).unwrap(), b"edited");
            }
        }
        let allow = Some(Some("output/src/A.java".into()));
        let preview =
            manifest_selected(repo.path(), std::slice::from_ref(&projection), &allow, true)
                .unwrap();
        assert!(!preview.writes_performed);
        assert_eq!(std::fs::read(&file).unwrap(), b"edited");
        manifest_selected(
            repo.path(),
            std::slice::from_ref(&projection),
            &allow,
            false,
        )
        .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"next");
        projection.artifacts.clear();
        projection.removed.insert("src/A.java".into());
        assert!(
            manifest_selected(repo.path(), std::slice::from_ref(&projection), &None, false)
                .is_err()
        );
        let removed = manifest_selected(
            repo.path(),
            std::slice::from_ref(&projection),
            &allow,
            false,
        )
        .unwrap();
        assert_eq!(removed.removed, ["output/src/A.java"]);
        assert!(!file.exists());

        std::fs::write(repo.path().join(".gitignore"), "/ignored/\n").unwrap();
        projection.root = repo.path().join("ignored");
        std::fs::create_dir_all(projection.root.join("src")).unwrap();
        std::fs::write(projection.root.join("src/A.java"), "disposable").unwrap();
        manifest_selected(repo.path(), &[projection], &None, false).unwrap();
        assert!(!repo.path().join("ignored/src/A.java").exists());
    }

    #[test]
    fn file_render_fans_out_without_reading_unselected_source_bodies() {
        let repo = tempfile::tempdir().unwrap();
        write_project_catalog_fixture(repo.path(), "a", "1.19.2").unwrap();
        crate::git_fixture::init(repo.path());
        std::fs::write(
            repo.path().join(CATALOG_PATH),
            fixture_catalog_json(r#"{
            "a":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"release","features":[]},
            "b":{"minecraft_version":"1.19.4","mod_version":"4.34.0","environment":"release","features":[]}
        }"#, "{}"),
        )
        .unwrap();
        let core = repo.path().join(CORE_ROOT);
        std::fs::create_dir_all(core.join("src/main/java")).unwrap();
        std::fs::write(core.join("src/main/java/A.java"), "class A {}\n").unwrap();
        std::fs::write(core.join("src/main/java/Unselected.java"), [255, 254]).unwrap();
        let cancellation = CancellationToken::new();
        let (_, _, all) = render_selected(
            repo.path(),
            repo.path(),
            &["src/main/java/A.java".into()],
            &[],
            &cancellation,
        )
        .unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|row| row.artifacts.len() == 1));
        let (_, _, one) = render_selected(
            repo.path(),
            repo.path(),
            &["src/main/java/A.java".into()],
            &["b".into()],
            &cancellation,
        )
        .unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].key, "b");
        assert_eq!(one[0].artifacts, all[1].artifacts);
    }

    #[test]
    fn manifest_scopes_inactive_destinations_to_their_authored_file() -> Result<()> {
        let repo = tempfile::tempdir()?;
        let project = repo.path().join("platform/minecraft/projections/example");
        std::fs::create_dir_all(&project)?;
        std::fs::write(
            repo.path().join(CATALOG_PATH),
            fixture_catalog_json(
                r#"{"example":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":[]}}"#,
                "{}",
            ),
        )?;
        crate::git_fixture::init(repo.path());
        std::fs::write(
            repo.path().join(".gitignore"),
            "/platform/minecraft/projections/\n",
        )?;
        let core = repo.path().join(CORE_ROOT);
        std::fs::create_dir_all(&core)?;
        std::fs::write(
            core.join("recipe.json"),
            "{% project_file_path_if targets.mc_1_19_2 'old/recipe.json' %}\n{}",
        )?;
        std::fs::write(
            core.join("other.json"),
            "{% project_file_path_if targets.mc_1_19_2 'old/other.json' %}\n{}",
        )?;
        std::fs::write(project.join("recipe.json"), "{}")?;
        std::fs::write(project.join("other.json"), "local")?;
        let (root, inventory, rendered) = render_selected(
            repo.path(),
            repo.path(),
            &["recipe.json".into()],
            &[],
            &CancellationToken::new(),
        )?;
        assert_eq!(rendered[0].removed, BTreeSet::from(["recipe.json".into()]));
        manifest_with_inventory(&root, &rendered, &None, false, Some(&inventory))?;
        assert_eq!(std::fs::read(project.join("old/recipe.json"))?, b"{}");
        assert!(!project.join("recipe.json").exists());
        assert_eq!(std::fs::read(project.join("other.json"))?, b"local");
        assert!(!project.join("old/other.json").exists());

        std::fs::write(
            core.join("recipe.json"),
            "{% project_file_path_if targets.mc_1_19_4 'old/recipe.json' %}\n{}",
        )?;
        let (root, inventory, rendered) = render_selected(
            repo.path(),
            repo.path(),
            &["recipe.json".into()],
            &[],
            &CancellationToken::new(),
        )?;
        assert_eq!(
            rendered[0].removed,
            BTreeSet::from(["old/recipe.json".into()])
        );
        manifest_with_inventory(&root, &rendered, &None, false, Some(&inventory))?;
        assert_eq!(std::fs::read(project.join("recipe.json"))?, b"{}");
        assert!(!project.join("old/recipe.json").exists());

        std::fs::write(
            core.join("recipe.json"),
            "{% project_file_if targets.mc_1_19_4 %}\n{% project_file_path_if targets.mc_1_19_4 'old/recipe.json' %}\n{}",
        )?;
        let (root, inventory, rendered) = render_selected(
            repo.path(),
            repo.path(),
            &["recipe.json".into()],
            &[],
            &CancellationToken::new(),
        )?;
        assert!(rendered[0].artifacts.is_empty());
        assert_eq!(
            rendered[0].removed,
            BTreeSet::from(["recipe.json".into(), "old/recipe.json".into()])
        );
        manifest_with_inventory(&root, &rendered, &None, false, Some(&inventory))?;
        assert!(!project.join("recipe.json").exists());
        assert_eq!(std::fs::read(project.join("other.json"))?, b"local");
        Ok(())
    }

    #[test]
    fn repeated_manifest_protects_dirty_outputs_and_never_writes_unselected_files() {
        let repo = tempfile::tempdir().unwrap();
        crate::git_fixture::init(repo.path());
        let root = repo.path().join("projections/example");
        let mut projection = RenderedProjection {
            key: "example".into(),
            root: root.clone(),
            removed: BTreeSet::new(),
            artifacts: [(
                "src/A.java".into(),
                ProjectedArtifact {
                    related_references: None,
                    source_path: format!("{CORE_ROOT}/src/A.java"),
                    source_bytes: b"first".to_vec(),
                    output_bytes: b"first".to_vec(),
                    overlay: None,
                },
            )]
            .into(),
        };
        let initial =
            manifest_selected(repo.path(), std::slice::from_ref(&projection), &None, false)
                .unwrap();
        assert!(initial.writes_performed);
        std::fs::write(root.join("src/unselected.java"), "keep").unwrap();
        projection
            .artifacts
            .get_mut("src/A.java")
            .unwrap()
            .output_bytes = b"second".to_vec();
        assert!(
            manifest_selected(repo.path(), std::slice::from_ref(&projection), &None, false)
                .is_err()
        );
        assert!(
            manifest_selected(
                repo.path(),
                std::slice::from_ref(&projection),
                &Some(Some("elsewhere".into())),
                false
            )
            .is_err()
        );
        let allowed = Some(Some("projections/example/src/A.java".into()));
        let report = manifest_selected(repo.path(), &[projection], &allowed, false).unwrap();
        assert_eq!(report.changed, ["projections/example/src/A.java"]);
        assert_eq!(std::fs::read(root.join("src/A.java")).unwrap(), b"second");
        assert_eq!(
            std::fs::read(root.join("src/unselected.java")).unwrap(),
            b"keep"
        );
        assert!(!root.join(super::super::sync::MANIFEST_FILE).exists());
    }

    #[test]
    fn dirty_overrides_are_scoped_and_status_includes_both_rename_paths() {
        assert!(!permits_dirty(&None, "a/b"));
        assert!(permits_dirty(&Some(None), "a/b"));
        assert!(permits_dirty(&Some(Some("a".into())), "a/b"));
        assert!(!permits_dirty(&Some(Some("a".into())), "ab/c"));
        let repo = tempfile::tempdir().unwrap();
        crate::git_fixture::init(repo.path());
        let out = repo.path().join("out");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("old"), b"renamed").unwrap();
        crate::git_fixture::stage(repo.path(), ".");
        crate::git_fixture::commit(repo.path(), "original");
        std::fs::rename(out.join("old"), out.join("new")).unwrap();
        crate::git_fixture::stage(repo.path(), ".");
        std::fs::write(out.join("untracked"), b"new file").unwrap();
        assert_eq!(
            dirty_paths(repo.path(), &["out".into()]).unwrap(),
            ["out/old", "out/new", "out/untracked"]
                .map(str::to_owned)
                .into()
        );
    }

    #[test]
    fn exact_selectors_do_not_expand_the_write_set() {
        let selectors = vec!["src/A.java".to_owned()];
        assert!(matches_selector(&selectors, "src/A.java"));
        assert!(!matches_selector(&selectors, "src/B.java"));
        assert!(!matches_selector(&selectors, "src/A.java/extra"));
        assert!(matches_selector(&["*".into()], "src/B.java"));
        assert!(matches_selector(&[], "src/B.java"));
    }

    #[test]
    fn selectors_reject_escape_and_ambiguous_match_all() {
        assert!(validate_selectors(&["../elsewhere".into()]).is_err());
        assert!(validate_selectors(&["*".into(), "src/A.java".into()]).is_err());
        assert!(require_matches(&["missing".into()], &BTreeSet::new(), "input").is_err());
    }
}
