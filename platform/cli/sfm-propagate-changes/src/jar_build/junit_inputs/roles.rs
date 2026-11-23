use super::MAX_METADATA_BYTES;
use super::Path;
use super::PreflightReport;
use super::exclusion_witness::ExclusionWitness;
use super::issue;
use super::read_input;
use super::role_binding::RoleBinding;
use super::role_input::RoleInput;
use super::role_selection::RoleSelection;
use super::sha256;
use super::target_recipe::TargetRecipe;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_inputs::CoreSelection;
use crate::source_projection::core_inputs::authored_input_path;
use crate::source_projection::core_inputs::authored_input_selector;
use crate::source_projection::core_inputs::render_core_input;
use crate::source_projection::core_inputs::validate_collection_selection;
use crate::source_projection::frozen_recipe_project::BUILD_GRADLE_TEMPLATE;
use crate::source_projection::frozen_recipe_project::frozen_recipe_metadata::reviewed_properties;
use std::collections::BTreeSet;
use std::str::from_utf8;

pub(super) fn check(
    report: &mut PreflightReport,
    repo: &Path,
    recipe: &TargetRecipe,
    selected: &RoleSelection,
) -> eyre::Result<(String, Vec<RoleBinding>)> {
    let (context, selection, selection_identity) = selected.for_target(&recipe.target)?;
    eyre::ensure!(
        context.minecraft_version == recipe.minecraft_version,
        "JUnit role context Minecraft version mismatch"
    );
    validate_collection_selection(&selection, &context)?;
    let unique: BTreeSet<_> = recipe
        .role_input_hashes
        .iter()
        .map(|role| role.path.as_str())
        .collect();
    eyre::ensure!(
        unique.len() == recipe.role_input_hashes.len(),
        "duplicate recipe role input path"
    );
    let exclusions: BTreeSet<_> = recipe
        .source_excludes
        .iter()
        .map(|role| role.output.as_str())
        .collect();
    eyre::ensure!(
        recipe.source_excludes.len() == 3 && exclusions.len() == 3,
        "JUnit role exclusions must uniquely cover main/test/gametest"
    );
    let mut bindings = Vec::new();
    for role in &recipe.role_input_hashes {
        let witnesses: Vec<_> = recipe
            .source_excludes
            .iter()
            .filter(|w| w.source_path == role.path)
            .collect();
        let checked = match witnesses.as_slice() {
            [] if role.path == BUILD_GRADLE_TEMPLATE => {
                build_gradle_role(report, repo, role, &selection, &context)
            }
            [] => exact_role(report, repo, role, &selection, &context),
            [witness] => exclusion_role(report, repo, role, witness, &selection, &context),
            _ => Err(eyre::eyre!("duplicate source-exclusion authored path")),
        };
        match checked {
            Ok(binding) => bindings.push(binding),
            Err(error) => issue(
                report,
                Some(&recipe.target),
                "test_only",
                "test_role_source_mismatch",
                format!("{error:#}"),
            ),
        }
    }
    eyre::ensure!(
        recipe
            .source_excludes
            .iter()
            .all(|w| unique.contains(w.source_path.as_str())),
        "source exclusion is not an explicit recipe role"
    );
    Ok((selection_identity, bindings))
}

fn build_gradle_role(
    report: &mut PreflightReport,
    repo: &Path,
    role: &RoleInput,
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> eyre::Result<RoleBinding> {
    let input = selection
        .inputs
        .get("build.gradle")
        .ok_or_else(|| eyre::eyre!("missing projected build.gradle"))?;
    eyre::ensure!(
        input.input == "build.gradle"
            && input.template
            && selection
                .inputs
                .values()
                .filter(|candidate| candidate.input == input.input)
                .count()
                == 1,
        "released build.gradle must be rendered from the uniquely selected root template"
    );
    let source = read_input(report, repo, BUILD_GRADLE_TEMPLATE, MAX_METADATA_BYTES)?;
    let artifact = render_core_input("build.gradle", input, source, context)?;
    let projected_sha256 = sha256(&artifact.output_bytes);
    eyre::ensure!(
        projected_sha256 == role.sha256,
        "rendered build.gradle differs from its release recipe"
    );
    Ok(RoleBinding {
        authored_input: artifact.source_path,
        selected_output: Some("build.gradle".to_owned()),
        declared_template: true,
        authored_sha256: sha256(&artifact.source_bytes),
        authored_bytes: artifact.source_bytes.len() as u64,
        projected_sha256,
        projected_bytes: artifact.output_bytes.len() as u64,
        recipe_role_sha256: role.sha256.clone(),
        binding_kind: "current_selected_build_gradle".to_owned(),
    })
}

fn exact_role(
    report: &mut PreflightReport,
    repo: &Path,
    role: &RoleInput,
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> eyre::Result<RoleBinding> {
    let output = authored_input_selector(&role.path)?;
    let selected = selection
        .inputs
        .get(output)
        .ok_or_else(|| eyre::eyre!("recipe role is not selected: {output}"))?;
    eyre::ensure!(
        selected.input == output,
        "recipe role has a different author"
    );
    let raw = read_input(report, repo, &role.path, MAX_METADATA_BYTES)?;
    let artifact = render_core_input(output, selected, raw, context)?;
    let projected_sha256 = sha256(&artifact.output_bytes);
    let reviewed = if output == "gradle.properties" {
        reviewed_properties(&artifact.output_bytes).map_err(|error| eyre::eyre!(error))?
    } else {
        artifact.output_bytes.clone()
    };
    eyre::ensure!(
        sha256(&reviewed) == role.sha256,
        "projected recipe role differs from release: {output}"
    );
    Ok(RoleBinding {
        authored_input: role.path.clone(),
        selected_output: Some(output.to_owned()),
        declared_template: selected.template,
        authored_sha256: sha256(&artifact.source_bytes),
        authored_bytes: artifact.source_bytes.len() as u64,
        projected_sha256,
        projected_bytes: artifact.output_bytes.len() as u64,
        recipe_role_sha256: role.sha256.clone(),
        binding_kind: "current_selected_recipe_input".to_owned(),
    })
}

pub(super) fn checked_source_lock(
    report: &mut PreflightReport,
    repo: &Path,
    recipe: &TargetRecipe,
    selected_roles: &RoleSelection,
) -> eyre::Result<Vec<u8>> {
    let (context, selection, _) = selected_roles.for_target(&recipe.target)?;
    let output = "sfm-toolchain.lock.json";
    let selected = selection
        .inputs
        .get(output)
        .ok_or_else(|| eyre::eyre!("missing selected toolchain lock"))?;
    eyre::ensure!(
        authored_input_path(&selected.input) == recipe.source_lock.path,
        "unreviewed selected lock input"
    );
    let raw = read_input(report, repo, &recipe.source_lock.path, MAX_METADATA_BYTES)?;
    let artifact = render_core_input(output, selected, raw, &context)?;
    eyre::ensure!(
        sha256(&artifact.output_bytes) == recipe.source_lock.sha256,
        "rendered source lock differs from its reviewed digest"
    );
    Ok(artifact.output_bytes)
}

pub(super) fn exclusion_role(
    report: &mut PreflightReport,
    repo: &Path,
    role: &RoleInput,
    witness: &ExclusionWitness,
    selection: &CoreSelection,
    context: &ProjectionContext,
) -> eyre::Result<RoleBinding> {
    validate_collection_selection(selection, context)?;
    let source_set = ["main", "test", "gametest"].into_iter().find(|set| {
        witness.output
            == format!(
                "gradle/source-excludes/{}/{set}-java.txt",
                context.minecraft_version
            )
    });
    eyre::ensure!(
        source_set.is_some() && witness.source_path == role.path && witness.sha256 == role.sha256,
        "source-exclusion role path/output/version/hash does not match the unchanged recipe: {}",
        role.path
    );
    let matches: Vec<_> = selection
        .inputs
        .iter()
        .filter(|(_, input)| authored_input_path(&input.input) == role.path)
        .collect();
    eyre::ensure!(
        matches.len() == 1 && matches[0].0 == &witness.output,
        "source-exclusion input/output is not uniquely selected for current context: {}",
        role.path
    );
    let (output, input) = matches[0];
    if input.template {
        eyre::ensure!(
            input.input == *output,
            "template rendering is not permitted outside exact frozen source-exclusion paths"
        );
    }
    let raw = read_input(report, repo, &role.path, MAX_METADATA_BYTES)?;
    let artifact = render_core_input(output, input, raw, context)?;
    let projected_sha = sha256(&artifact.output_bytes);
    eyre::ensure!(
        projected_sha == role.sha256,
        "rendered source-exclusion pin mismatch for {}: expected {}, actual {projected_sha}",
        role.path,
        role.sha256
    );
    let patterns: Vec<_> = from_utf8(&artifact.output_bytes)?
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.replace('\\', "/"))
        .collect();
    eyre::ensure!(
        patterns == witness.patterns,
        "rendered source-exclusion patterns changed: {}",
        role.path
    );
    Ok(RoleBinding {
        authored_input: artifact.source_path,
        selected_output: Some(output.clone()),
        declared_template: input.template,
        authored_sha256: sha256(&artifact.source_bytes),
        authored_bytes: artifact.source_bytes.len() as u64,
        projected_sha256: projected_sha,
        projected_bytes: artifact.output_bytes.len() as u64,
        recipe_role_sha256: role.sha256.clone(),
        binding_kind: "current_selected_source_exclusion".to_owned(),
    })
}
