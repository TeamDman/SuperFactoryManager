//! Test-only readers shared by the bounded authored-core slice regressions.
//!
//! Historical objects are witnesses here, never production rendering inputs.
//! No helper writes a catalog, source, generated project or Git configuration.

#![cfg(test)]

use super::candidate_lock::checked_directory;
use super::candidate_lock::checked_file;
use super::context::ProjectionContext;
use super::core_catalog::CoreCatalog;
use super::core_features::CoreFeatureDefinition;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::CoreSelection;
use super::core_inputs::select_core_inputs;
use super::provenance::sha256;
use super::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::cell::Ref;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

const MAX_SOURCE_BYTES: u64 = 1024 * 1024;
const MAX_BLOB_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_BLOB_COUNT: usize = 128;

pub(super) struct CoreTestFixture {
    pub core: PathBuf,
    pub metadata: CoreProjectInputs,
    pub features: SfmProjectionFeatureRegistry,
    catalog: CoreCatalog,
    selection_cache: RefCell<Option<TestSelectionSnapshot>>,
}

struct TestSelectionSnapshot {
    context_json: String,
    metadata: CoreProjectInputs,
    inventory: CoreFileInventory,
    selection: CoreSelection,
}

impl CoreTestFixture {
    pub(super) fn load() -> Result<Self> {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(3)
            .ok_or_else(|| eyre::eyre!("CLI crate must be three levels below the repository"))?;
        let catalog = CoreCatalog::load(repository, repository)?;
        let core = checked_directory(&catalog.repo_root.join(CORE_ROOT))?;
        let metadata = CoreProjectInputs::for_catalog(&catalog)?;
        let features = catalog.feature_registry.clone();
        Ok(Self {
            core,
            metadata,
            features,
            catalog,
            selection_cache: RefCell::new(None),
        })
    }

    /// Reuse only the last successful selection within this test fixture.
    /// Compare complete values, not timestamps or addresses. Source bytes are
    /// deliberately not cached: callers still read and verify every selected
    /// source, and direct mutation tests retain the fresh selector.
    pub(super) fn selection_for_assertion(
        &self,
        context: &ProjectionContext,
        inventory: &CoreFileInventory,
    ) -> Result<Ref<'_, CoreSelection>> {
        let context_json = facet_json::to_string(context)?;
        let hit = self
            .selection_cache
            .try_borrow()?
            .as_ref()
            .is_some_and(|snapshot| {
                snapshot.context_json == context_json
                    && snapshot.metadata == self.metadata
                    && snapshot.inventory == *inventory
            });
        if !hit {
            let selection = select_core_inputs(&self.metadata, context, inventory)?;
            *self.selection_cache.try_borrow_mut()? = Some(TestSelectionSnapshot {
                context_json,
                metadata: self.metadata.clone(),
                inventory: inventory.clone(),
                selection,
            });
        }
        Ok(Ref::map(self.selection_cache.try_borrow()?, |snapshot| {
            &snapshot
                .as_ref()
                .expect("successful fixture selection")
                .selection
        }))
    }

    /// Start with the real catalog's target mapping, then validate an explicit
    /// test feature set. Current release/dev feature defaults are not inherited.
    pub(super) fn context(&self, target: &str, enabled: &[&str]) -> Result<ProjectionContext> {
        let (key, entry) = self
            .catalog
            .catalog
            .0
            .iter()
            .find(|(_, entry)| entry.target_id().is_ok_and(|id| id == target))
            .ok_or_else(|| eyre::eyre!("catalog has no context for target `{target}`"))?;
        let mut explicit = entry.clone();
        explicit.features = enabled
            .iter()
            .map(|feature| (*feature).to_owned())
            .collect();
        self.features.validate_entry(&explicit)?;
        let mut context = self.catalog.context(key)?;
        context.features = explicit.feature_flags(&self.features)?;
        Ok(context)
    }

    /// Explicit named feature-off controls for immutable historical source and
    /// omission checks. Current catalog feature selections remain untouched.
    pub(super) fn historical_feature_off_catalog_context(
        &self,
        key: &str,
    ) -> Result<ProjectionContext> {
        let mut historical = self.catalog.catalog.entry(key)?.clone();
        historical.features.clear();
        self.features.validate_entry(&historical)?;
        let mut context = self.catalog.context(key)?;
        context.features = historical.feature_flags(&self.catalog.feature_registry)?;
        Ok(context)
    }

    pub(super) fn read_source(&self, relative: &str) -> Result<Vec<u8>> {
        ensure!(
            relative.starts_with("src/") && relative.ends_with(".java"),
            "test source must be a core-relative Java input"
        );
        read_bounded(&checked_file(&self.core, relative)?, MAX_SOURCE_BYTES)
    }
}

/// The immutable original 180-owner registry is historical evidence only.
/// Current contexts and per-owner contracts continue using the actual catalog.
pub(super) fn historical_feature_registry() -> Result<(&'static [u8], SfmProjectionFeatureRegistry)>
{
    let bytes = include_bytes!(
        "../../tests/fixtures/source_projection/feature-definitions-original180.json"
    );
    Ok((bytes, validate_historical_feature_registry(bytes)?))
}

fn validate_historical_feature_registry(bytes: &[u8]) -> Result<SfmProjectionFeatureRegistry> {
    ensure!(
        bytes.len() == 30254
            && sha256(bytes)
                == "sha256:38d9a82444b8478e80018a51ebcbd99a959788f3ccf38237d4175455be810b83",
        "immutable original180 registry witness changed"
    );
    let definitions = SfmProjectionFeatureRegistry::from_json(std::str::from_utf8(bytes)?)?;
    ensure!(
        definitions.0.len() == 180,
        "historical registry owner count changed"
    );
    Ok(definitions)
}

/// Callers resolve the file against their checked repository/core boundary.
pub(super) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    ensure!(
        limit > 0 && limit <= MAX_BLOB_TOTAL_BYTES,
        "invalid bounded fixture read limit"
    );
    let file = fs::File::open(path).wrap_err_with(|| format!("cannot open {}", path.display()))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= limit,
        "fixture file is not regular or exceeds its {limit}-byte limit"
    );
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "fixture grew beyond its read limit"
    );
    Ok(bytes)
}

pub(super) fn read_git_blobs(
    repository: &Path,
    oids: &BTreeSet<String>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    ensure!(
        oids.len() <= MAX_BLOB_COUNT,
        "too many bounded fixture blobs"
    );
    ensure!(
        oids.iter().all(|oid| {
            oid.len() == 40
                && oid
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        }),
        "fixture object IDs must be exact lowercase SHA-1 blobs"
    );
    if oids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let repo = gix::open_opts(repository, gix::open::Options::isolated())?;
    let mut blobs = BTreeMap::new();
    let mut total = 0_u64;
    for oid in oids {
        let id = gix::ObjectId::from_hex(oid.as_bytes())?;
        let header = repo.find_header(id)?;
        ensure!(
            header.kind() == gix::objs::Kind::Blob,
            "expected a fixture blob"
        );
        total = total
            .checked_add(header.size())
            .ok_or_else(|| eyre::eyre!("fixture size overflow"))?;
        ensure!(
            header.size() <= MAX_SOURCE_BYTES && total <= MAX_BLOB_TOTAL_BYTES,
            "fixture blobs exceed their individual/aggregate limits"
        );
        let mut blob = repo.find_blob(id)?;
        ensure!(
            blob.data.len() as u64 == header.size(),
            "fixture blob size changed"
        );
        let verified =
            gix::objs::compute_hash(repo.object_hash(), gix::objs::Kind::Blob, &blob.data)?;
        ensure!(
            verified == id,
            "offline fixture raw blob verification failed"
        );
        blobs.insert(oid.clone(), blob.take_data());
    }
    Ok(blobs)
}

#[test]
fn fixture_selection_reuses_only_complete_equal_inputs() -> Result<()> {
    let fixture = CoreTestFixture::load()?;
    let inventory = super::core_inputs::discover_core_source_files(&fixture.core)?;
    let off = fixture.context("1.19.2", &[])?;
    let fresh = select_core_inputs(&fixture.metadata, &off, &inventory)?;
    {
        let first = fixture.selection_for_assertion(&off, &inventory)?;
        let repeated = fixture.selection_for_assertion(&off, &inventory)?;
        assert!(std::ptr::eq(&*first, &*repeated));
        assert_eq!(&*repeated, &fresh);
    }
    let on = fixture.context("1.19.2", &["client_theme"])?;
    assert_eq!(
        &*fixture.selection_for_assertion(&on, &inventory)?,
        &select_core_inputs(&fixture.metadata, &on, &inventory)?
    );
    let mut added = inventory.clone();
    added
        .paths
        .insert("src/main/resources/selection-cache-probe.txt".into());
    assert_eq!(
        &*fixture.selection_for_assertion(&on, &added)?,
        &select_core_inputs(&fixture.metadata, &on, &added)?
    );
    assert_eq!(&*fixture.selection_for_assertion(&off, &inventory)?, &fresh);
    Ok(())
}

#[test]
fn fixture_selection_never_hides_changed_metadata_or_invalid_inputs() -> Result<()> {
    let mut fixture = CoreTestFixture::load()?;
    let inventory = super::core_inputs::discover_core_source_files(&fixture.core)?;
    let context = fixture.context("1.19.2", &[])?;
    drop(fixture.selection_for_assertion(&context, &inventory)?);
    let original = fixture.metadata.targets.remove("1.19.2").unwrap();
    assert!(
        fixture
            .selection_for_assertion(&context, &inventory)
            .is_err()
    );
    assert!(
        fixture
            .selection_for_assertion(&context, &inventory)
            .is_err()
    );
    fixture.metadata.targets.insert("1.19.2".into(), original);
    let mut bad_inventory = inventory.clone();
    bad_inventory.paths.insert("src/CON.java".into());
    assert!(
        fixture
            .selection_for_assertion(&context, &bad_inventory)
            .is_err()
    );
    let mut missing_feature = context.clone();
    missing_feature.features.remove("client_theme");
    assert!(
        fixture
            .selection_for_assertion(&missing_feature, &inventory)
            .is_err()
    );
    assert_eq!(
        &*fixture.selection_for_assertion(&context, &inventory)?,
        &select_core_inputs(&fixture.metadata, &context, &inventory)?
    );
    Ok(())
}

#[test]
fn current_catalog_selections_stay_distinct_from_historical_feature_off_controls() -> Result<()> {
    let fixture = CoreTestFixture::load()?;
    assert_eq!(fixture.catalog.catalog.0.len(), 74);
    let counts =
        fixture
            .catalog
            .catalog
            .0
            .keys()
            .fold(BTreeMap::<&str, usize>::new(), |mut counts, key| {
                *counts.entry(key.split_once('/').unwrap().0).or_default() += 1;
                counts
            });
    assert_eq!(
        counts,
        BTreeMap::from([
            ("sfm-dev", 10),
            ("sfm-4.34.0", 10),
            ("sfm-4.34.0-extended", 10),
            ("sfm-4.35.0", 10),
            ("sfm-4.35.0-extended", 10),
            ("sfm-4.34.0-issue610", 1),
            ("sfm-4.35.0-issue610", 1),
            ("sfm-4.34.0-issue610-visual", 1),
            ("sfm-4.35.0-issue610-visual", 1),
            ("sfm-4.34.0-issue610-portable", 10),
            ("sfm-4.35.0-issue610-portable", 10),
        ])
    );
    assert_eq!(counts["sfm-dev"] + counts["sfm-4.34.0"], 20);
    for (key, entry) in &fixture.catalog.catalog.0 {
        let release_features = || {
            let mut features = BTreeSet::from([
                "recipe_namespace",
                "quantity_sensitive_extraction_progress",
                "french_localization",
                "brazilian_portuguese_localization_update",
                "configurable_label_gun_chat",
                "itemless_buffer_loot_fix",
            ]);
            if matches!(
                entry.minecraft_version.as_str(),
                "1.20.3" | "1.20.4" | "1.21" | "1.21.1" | "26.1.2"
            ) {
                features.insert("tunnelled_capability_invalidation");
            }
            if entry.minecraft_version == "26.1.2" {
                features.insert("mekanism_producer_outputs");
            }
            features
        };
        if key.starts_with("sfm-4.35.0/") {
            assert_eq!(entry.mod_version.to_string(), "4.35.0");
            assert_eq!(
                entry
                    .features
                    .iter()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>(),
                release_features(),
                "{key}"
            );
        } else if key.starts_with("sfm-4.34.0/") {
            assert_eq!(entry.mod_version.to_string(), "4.34.0");
            assert!(entry.features.is_empty(), "{key}");
        } else if key == "sfm-4.34.0-issue610/mc-1.21.1" {
            assert_eq!(
                entry
                    .features
                    .iter()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>(),
                BTreeSet::from([
                    "locked_dependency_projection",
                    "issue_610_progress_tests",
                    "projection_test_directory_search",
                ])
            );
        } else if key == "sfm-4.35.0-issue610/mc-1.21.1" {
            let mut expected = release_features();
            expected.extend([
                "shared_neoforge_1211_sources",
                "extended_release_regressions",
                "locked_dependency_projection",
                "issue_610_progress_tests",
                "projection_test_directory_search",
            ]);
            assert_eq!(
                entry
                    .features
                    .iter()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>(),
                expected
            );
        }
    }
    for (visual_key, acceptance_key) in [
        (
            "sfm-4.34.0-issue610-visual/mc-1.21.1",
            "sfm-4.34.0-issue610/mc-1.21.1",
        ),
        (
            "sfm-4.35.0-issue610-visual/mc-1.21.1",
            "sfm-4.35.0-issue610/mc-1.21.1",
        ),
    ] {
        let visual = fixture.catalog.catalog.entry(visual_key)?;
        let acceptance = fixture.catalog.catalog.entry(acceptance_key)?;
        let mut expected = acceptance
            .features
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        // Visual fixtures use private source trees; only the acceptance project opts in.
        expected.remove("shared_neoforge_1211_sources");
        expected.extend([
            "canvas_indexed_document",
            "canvas_text_editor",
            "client_actions",
            "client_properties",
            "client_theme",
            "command_palette",
            "editor_document_panels",
            "editor_documents",
            "explorer_navigation",
            "explorer_search",
            "file_explorer",
            "game_puppet_runtime",
            "inspection_workspace",
            "issue_610_visual_evidence",
            "keyboard_profiles",
            "single_line_input",
            "syntax_languages",
            "workspace_directional_opening",
            "workspace_panel_metadata",
            "workspace_panels",
            "workspace_stack_controls",
        ]);
        assert_eq!(
            visual
                .features
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            expected
        );
        assert_eq!(visual.minecraft_version, acceptance.minecraft_version);
        assert_eq!(visual.environment, acceptance.environment);
    }
    let inventory = super::core_inputs::discover_core_source_files(&fixture.core)?;
    for (key, entry) in &fixture.catalog.catalog.0 {
        let current = fixture.catalog.context(key)?;
        let historical = fixture.historical_feature_off_catalog_context(key)?;
        let enabled = current
            .features
            .iter()
            .filter(|(_, enabled)| **enabled)
            .map(|(name, _)| name.clone())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            enabled,
            entry.features.iter().cloned().collect::<BTreeSet<_>>(),
            "{key}"
        );
        assert!(
            historical.features.values().all(|enabled| !enabled),
            "{key}"
        );
        assert_eq!(
            historical.minecraft_version, current.minecraft_version,
            "{key}"
        );
        assert_eq!(historical.environment, current.environment, "{key}");
        assert_eq!(historical.preset, current.preset, "{key}");
        assert_eq!(historical.projection_key, current.projection_key, "{key}");
        assert_eq!(historical.targets, current.targets, "{key}");
        // Both views use the production selector. Neither view changes the catalog
        // or substitutes an empty inventory to conceal selected inputs.
        super::core_inputs::select_core_inputs(&fixture.metadata, &current, &inventory)?;
        super::core_inputs::select_core_inputs(&fixture.metadata, &historical, &inventory)?;
    }
    let current = fixture.catalog.context("sfm-dev/mc-1.19.2")?;
    let historical = fixture.historical_feature_off_catalog_context("sfm-dev/mc-1.19.2")?;
    assert!(current.features["document_history"]);
    assert!(!historical.features["document_history"]);
    assert!(fixture.catalog.context("sfm-dev/mc-1.19.2")?.features["document_history"]);
    Ok(())
}

#[test]
fn unrelated_current_owners_do_not_change_historical_registry_receipt() -> Result<()> {
    let fixture = CoreTestFixture::load()?;
    let (before, historical) = historical_feature_registry()?;
    for name in ["font_render_surface_audit", "locked_dependency_projection"] {
        assert!(!historical.0.contains_key(name));
        let context = fixture.context("1.19.2", &[name])?;
        assert!(context.features[name]);
    }
    // A valid unrelated future owner changes only this private current view.
    // The retained historical receipt is neither derived from nor stripped out
    // of a live registry, and current catalog defaults remain unchanged.
    let mut current = fixture.features.clone();
    current.0.insert(
        "historical_receipt_unrelated_owner".into(),
        CoreFeatureDefinition {
            supported_targets: vec!["1.19.2".into()],
            requires: vec![],
        },
    );
    current.validate()?;
    let mut entry = fixture.catalog.catalog.entry("sfm-dev/mc-1.19.2")?.clone();
    entry.features = vec!["historical_receipt_unrelated_owner".into()];
    current.validate_entry(&entry)?;
    let (after, unchanged) = historical_feature_registry()?;
    assert_eq!(before, after);
    assert!(historical.names().eq(unchanged.names()));
    assert!(
        !unchanged
            .0
            .contains_key("historical_receipt_unrelated_owner")
    );
    Ok(())
}

#[test]
fn historical_registry_receipt_rejects_any_byte_drift() -> Result<()> {
    let (bytes, _) = historical_feature_registry()?;
    let mut damaged = bytes.to_vec();
    damaged[0] ^= 1;
    assert!(validate_historical_feature_registry(&damaged).is_err());
    let mut extra_blank_line = bytes.to_vec();
    extra_blank_line.push(b'\n');
    assert!(validate_historical_feature_registry(&extra_blank_line).is_err());
    let crlf = std::str::from_utf8(bytes)?.replace('\n', "\r\n");
    assert!(validate_historical_feature_registry(crlf.as_bytes()).is_err());
    Ok(())
}

#[test]
fn bounded_blob_fixture_reader_checks_real_repository_objects() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let repo = gix::init(dir.path())?;
    let bytes = [0xff, 0, b'\n', 42];
    let oid = repo.write_blob(bytes)?.to_string();
    let blobs = read_git_blobs(dir.path(), &BTreeSet::from([oid.clone()]))?;
    assert_eq!(blobs[&oid], bytes);
    for invalid in [
        "0".repeat(40),
        "HEAD".to_owned(),
        repo.empty_tree().id().to_string(),
        repo.write_blob(vec![0; MAX_SOURCE_BYTES as usize + 1])?
            .to_string(),
    ] {
        assert!(read_git_blobs(dir.path(), &BTreeSet::from([invalid])).is_err());
    }
    Ok(())
}

#[test]
fn bounded_fixture_file_reader_refuses_invalid_limits_and_oversized_files() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("bounded.txt");
    fs::write(&path, b"fixture")?;
    assert_eq!(read_bounded(&path, 7)?, b"fixture");
    assert!(read_bounded(&path, 6).is_err());
    assert!(read_bounded(&path, 0).is_err());
    assert!(read_bounded(&path, MAX_BLOB_TOTAL_BYTES + 1).is_err());
    assert!(read_bounded(temp.path(), 7).is_err());
    Ok(())
}

#[test]
fn offline_fixture_reader_refuses_nonblob_identifiers_before_starting_git() {
    for identifier in [
        "HEAD:src/Example.java".to_owned(),
        "A123".to_owned(),
        "A".repeat(40),
    ] {
        assert!(read_git_blobs(Path::new("."), &BTreeSet::from([identifier])).is_err());
    }
}

/// Demo conveniences are opt-in inputs; the release name is not a selector.
#[test]
fn demo_instrumentation_and_project_search_require_explicit_features() -> Result<()> {
    let fixture = CoreTestFixture::load()?;
    let inventory = super::core_inputs::discover_core_source_files(&fixture.core)?;
    let search = fixture.read_source("src/test/java/ca/teamdman/sfml/test/SFMLTests.java")?;
    let managed = [
        "src/gametest/java/ca/teamdman/sfm/gametest/puppet/action/ManagedSessionPuppetAction.java",
        "src/gametest/java/ca/teamdman/sfm/gametest/puppet/definition/ManagedSuperflatSessionGamePuppet.java",
    ];
    for (key, entry) in &fixture.catalog.catalog.0 {
        let context = fixture.catalog.context(key)?;
        let explicit_search = context.features["projection_test_directory_search"];
        if key.starts_with("sfm-4.34.0/") {
            assert!(!explicit_search, "{key}");
        }
        assert_eq!(
            explicit_search,
            entry
                .features
                .contains(&"projection_test_directory_search".to_owned())
        );
        let enabled = explicit_search || context.features["client_properties"];
        let rendered = super::render_java_source(std::str::from_utf8(&search)?, &context)?;
        assert_eq!(rendered.contains("while (cwd != null) {"), enabled, "{key}");
        assert_eq!(
            rendered.contains("for (int i = 0; i < 5; i++) {"),
            !enabled,
            "{key}"
        );
        let selection = fixture.selection_for_assertion(&context, &inventory)?;
        for path in managed {
            assert_eq!(
                selection.inputs.contains_key(path),
                context.features["game_puppet_runtime"],
                "{key}: {path}"
            );
            if context.features["game_puppet_runtime"] {
                let source = fixture.read_source(path)?;
                let rendered = super::render_java_source(std::str::from_utf8(&source)?, &context)?;
                assert!(
                    rendered.contains("public final class Managed"),
                    "{key}: {path}"
                );
            }
        }
    }
    Ok(())
}

fn strip_neoform_section(rendered: &str) -> String {
    let Some(start) = rendered.find("  \"neoform\": {") else {
        return rendered.to_owned();
    };
    let Some(schema_rel) = rendered[start..].find("  \"schema_version\":") else {
        return rendered.to_owned();
    };
    format!("{}{}", &rendered[..start], &rendered[start + schema_rel..])
}

#[test]
fn historical_2612_lock_is_isolated_from_all_runnable_catalog_contexts() -> Result<()> {
    let fixture = CoreTestFixture::load()?;
    let historical = include_bytes!("fixtures/released-2612-original-schema2.json");
    assert_eq!(historical.len(), 50_153);
    assert_eq!(
        sha256(historical),
        "sha256:475d2e71d7d640d6520a62e109e647308f5fff309bc8d57b02b45ce0c1aac0de"
    );
    let path = "sfm-toolchain.lock.json";
    let inventory = CoreFileInventory::discover_paths(&fixture.core, [path.to_owned()])?;
    let source = fs::read_to_string(checked_file(&fixture.core, path)?)?;
    let prepared = super::PreparedSource::parse(&source)?;
    let render = |context: &ProjectionContext| -> Result<String> {
        let selection = fixture.selection_for_assertion(context, &inventory)?;
        assert_eq!(selection.inputs[path].input, path);
        prepared.render(&context.bindings()?)
    };
    let mut historical_keys = Vec::new();
    for (key, entry) in &fixture.catalog.catalog.0 {
        let context = fixture.catalog.context(key)?;
        let bytes = render(&context)?;
        let stripped = strip_neoform_section(&bytes);
        if stripped.as_bytes() == historical {
            historical_keys.push(key.as_str());
            continue;
        }
        let bytes = if context.features["shared_neoforge_1211_sources"] {
            let owner = format!(r#""catalog_projection": "{key}""#);
            assert_eq!(bytes.matches(&owner).count(), 2, "{key}");
            let mut private = context.clone();
            private
                .features
                .insert("shared_neoforge_1211_sources".into(), false);
            render(&private)?
        } else {
            bytes
        };
        match key.as_str() {
            "sfm-dev/mc-1.21.0" => {
                assert_eq!(
                    sha256(strip_neoform_section(&bytes).as_bytes()),
                    "sha256:544aec8a496f97c6642b799ebee0dea2ae7623c905cd0f3e575d4feaa1544ad8",
                    "{key}"
                );
            }
            "sfm-dev/mc-1.21.1" => {
                assert_eq!(
                    sha256(strip_neoform_section(&bytes).as_bytes()),
                    "sha256:6fc9882b837993f4bb9ed4f220a25ae013bbb3fa86a5da7d4a3be5f89be48c38",
                    "{key}"
                );
            }
            "sfm-dev/mc-26.1.2" => {
                assert_eq!(
                    sha256(strip_neoform_section(&bytes).as_bytes()),
                    "sha256:be3ebf483aee934a7951377efdb9bfbd2629cbd5cc979b8935b0c302282ec9e4",
                    "{key}"
                );
            }
            _ => {
                let schema = if context.features["locked_dependency_projection"] {
                    4
                } else {
                    2
                };
                let expected = sha256(
                    super::core_release_project_role_fixtures::projected_test_lock(
                        entry.target_id()?,
                        schema,
                    ),
                );
                assert_eq!(sha256(bytes.as_bytes()), expected, "{key}");
            }
        }
    }
    assert_eq!(fixture.catalog.catalog.0.len(), 74);
    assert_eq!(historical_keys, ["sfm-4.34.0/mc-26.1.2"]);
    for (locked, producer_outputs, strip_for_historical, expected) in [
        (false, false, true, historical.as_slice()),
        (
            false,
            true,
            false,
            super::core_release_project_role_fixtures::projected_test_lock("26.1.2", 2),
        ),
        (
            true,
            false,
            false,
            super::core_release_project_role_fixtures::projected_test_lock("26.1.2", 4),
        ),
        (
            true,
            true,
            false,
            super::core_release_project_role_fixtures::projected_test_lock("26.1.2", 4),
        ),
    ] {
        let mut context = fixture.catalog.context("sfm-4.34.0/mc-26.1.2")?;
        context
            .features
            .insert("locked_dependency_projection".into(), locked);
        context
            .features
            .insert("mekanism_producer_outputs".into(), producer_outputs);
        let rendered = render(&context)?;
        let actual = if strip_for_historical {
            strip_neoform_section(&rendered)
        } else {
            rendered
        };
        assert_eq!(sha256(actual.as_bytes()), sha256(expected));
    }
    Ok(())
}
