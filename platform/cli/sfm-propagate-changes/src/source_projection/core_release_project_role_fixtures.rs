//! Test-only release project inputs from the actual selector and collector.
//! No Git fallback, generated-output reads, writes or dependency acquisition.
//! The immutable checkout's selector inputs are prepared once per test process;
//! requested role bytes are freshly read and rendered for every caller.

use super::candidate_lock::checked_file;
use super::context::ProjectionContext;
use super::core_catalog::CoreCatalog;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::CoreSelection;
use super::core_inputs::MAX_CORE_FILE_BYTES;
use super::core_inputs::authored_input_path;
use super::core_inputs::render_core_input;
use super::core_inputs::validate_collection_selection;
use super::core_slice_test_support::read_bounded;
use super::frozen_recipe_project::BUILD_GRADLE_TEMPLATE;
use super::projection_definition::SUPPORTED_TARGETS;
use super::released_native_inputs::mirrored_role_paths;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::OnceLock;

type ReleaseSelections = BTreeMap<String, (ProjectionContext, CoreSelection)>;

fn workspace_repository() -> &'static std::path::Path {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("CLI test crate must be below repository")
}

#[tracing::instrument(name = "frozen_recipe.fixture_roles", skip_all, fields(target))]
pub(crate) fn release_project_role_outputs(
    target: &str,
    wanted: &BTreeSet<String>,
) -> eyre::Result<BTreeMap<String, Vec<u8>>> {
    static SELECTIONS: OnceLock<Result<ReleaseSelections, String>> = OnceLock::new();
    let selections = SELECTIONS
        .get_or_init(|| load_workspace_selections().map_err(|error| format!("{error:?}")))
        .as_ref()
        .map_err(|error| eyre::eyre!("release role fixture setup failed: {error}"))?;
    let (context, selection) = selections
        .get(target)
        .ok_or_else(|| eyre::eyre!("unknown release role fixture target: {target}"))?;
    release_project_role_outputs_selected(workspace_repository(), context, selection, wanted)
}

fn load_workspace_selections() -> eyre::Result<ReleaseSelections> {
    let repository = workspace_repository();
    let catalog = CoreCatalog::load(repository, repository)?;
    let metadata = CoreProjectInputs::for_catalog(&catalog)?;
    let selector = metadata.validated_selector(&catalog.feature_registry)?;
    let inventory =
        CoreFileInventory::discover_paths(&repository.join(CORE_ROOT), mirrored_role_paths()?)?;
    let mut selections = BTreeMap::new();
    for (target, _) in SUPPORTED_TARGETS {
        let context = catalog.context(&format!("sfm-4.34.0/mc-{target}"))?;
        let selection = selector.select(&context, &inventory)?;
        selections.insert(target.to_owned(), (context, selection));
    }
    Ok(selections)
}

pub(super) fn release_project_role_outputs_selected(
    repository: &std::path::Path,
    context: &super::context::ProjectionContext,
    selection: &super::core_inputs::CoreSelection,
    wanted: &BTreeSet<String>,
) -> eyre::Result<BTreeMap<String, Vec<u8>>> {
    validate_collection_selection(selection, context)?;
    let mut outputs = BTreeMap::new();
    for (output, selected) in &selection.inputs {
        let source_path = authored_input_path(&selected.input);
        if source_path == BUILD_GRADLE_TEMPLATE && output == "build.gradle" {
            ensure!(selected.template, "release build.gradle must be a template");
        }
        if !wanted.contains(&source_path) {
            continue;
        }
        let bytes = read_bounded(
            &checked_file(repository, &source_path)?,
            MAX_CORE_FILE_BYTES,
        )?;
        let artifact = render_core_input(output, selected, bytes, context)?;
        ensure!(
            selected.input == *output,
            "reviewed role must come from its canonical path"
        );
        ensure!(
            outputs.insert(source_path, artifact.output_bytes).is_none(),
            "release project fixture has an ambiguous authored input"
        );
    }
    ensure!(
        outputs.len() == wanted.len(),
        "release recipe fixture has unselected requested inputs"
    );
    Ok(outputs)
}

/// The real lock template is shared by the released and extended catalog entries.
pub(crate) fn projected_test_lock(target: &str, schema: u8) -> &'static [u8] {
    static LOCKS: OnceLock<BTreeMap<(String, u8), Vec<u8>>> = OnceLock::new();
    let locks = LOCKS.get_or_init(|| {
        let repo = workspace_repository();
        let catalog = CoreCatalog::load(repo, repo).expect("load lock fixture catalog");
        let metadata = CoreProjectInputs::for_catalog(&catalog).expect("load target metadata");
        let output = "sfm-toolchain.lock.json";
        let inventory =
            CoreFileInventory::discover_paths(&repo.join(CORE_ROOT), [output.to_owned()])
                .expect("discover canonical lock");
        let source = read_bounded(&repo.join(CORE_ROOT).join(output), MAX_CORE_FILE_BYTES)
            .expect("read canonical lock");
        let mut locks = BTreeMap::new();
        for (target, _) in SUPPORTED_TARGETS {
            for (schema, family) in [(2, "sfm-4.35.0"), (4, "sfm-4.35.0-extended")] {
                let mut context = catalog
                    .context(&format!("{family}/mc-{target}"))
                    .expect("resolve fixture projection");
                // The target/schema fixture uses the private source tree shared by older releases.
                context
                    .features
                    .insert("shared_neoforge_1211_sources".into(), false);
                let selection =
                    super::core_inputs::select_core_inputs(&metadata, &context, &inventory)
                        .expect("select canonical lock");
                let artifact =
                    render_core_input(output, &selection.inputs[output], source.clone(), &context)
                        .expect("render target lock");
                locks.insert((target.to_owned(), schema), artifact.output_bytes);
            }
        }
        locks
    });
    &locks[&(target.to_owned(), schema)]
}

pub(crate) fn all_project_properties() -> eyre::Result<BTreeMap<String, Vec<u8>>> {
    let repo = workspace_repository();
    let catalog = CoreCatalog::load(repo, repo)?;
    let metadata = CoreProjectInputs::for_catalog(&catalog)?;
    let output = "gradle.properties";
    let inventory = CoreFileInventory::discover_paths(&repo.join(CORE_ROOT), [output.to_owned()])?;
    let source = read_bounded(&repo.join(CORE_ROOT).join(output), MAX_CORE_FILE_BYTES)?;
    catalog
        .catalog
        .0
        .keys()
        .map(|key| {
            let context = catalog.context(key)?;
            let selection =
                super::core_inputs::select_core_inputs(&metadata, &context, &inventory)?;
            let artifact =
                render_core_input(output, &selection.inputs[output], source.clone(), &context)?;
            Ok((key.clone(), artifact.output_bytes))
        })
        .collect()
}
