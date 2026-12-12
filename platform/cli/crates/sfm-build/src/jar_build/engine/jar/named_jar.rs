#[cfg(test)]
use super::named_jar_output::require_named_jar_output_path;
use super::specialsource_launch::SPECIALSOURCE_LOCAL_FILE_LIMIT;
use super::specialsource_launch::require_specialsource_normal_absolute_path;
use crate::jar_build::engine::compile::ensure_projection_client_plan;
use crate::jar_build::engine::compile::read_named_authenticated_file;
use crate::jar_build::engine::compile::require_named_regular_file;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::fresh_jar_output;
use crate::jar_build::engine::model::BuildPlan;
use crate::jar_build::engine::model::LoaderToolchainKind;
use crate::source_projection;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

// Exact named Jar admission; dependency
// remapping and legacy launch retain their separate boundaries.
pub(in crate::jar_build::engine) const NAMED_JAR_TOOL_COORDINATE: &str =
    "net.md-5:SpecialSource:1.11.0:shaded";

pub(in crate::jar_build::engine) const NAMED_JAR_TOOL_HASH: &str =
    "blake3:f9134682aaae921bcef5a98a75f058145b0bf113";

pub(in crate::jar_build::engine) const NAMED_JAR_MAIN: &str =
    "net.md_5.specialsource.SpecialSource";

pub(in crate::jar_build::engine) const NAMED_JAR_MAX_CLASSPATH: usize = 256;

pub(in crate::jar_build::engine) const NAMED_JAR_MAX_HELD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub(in crate::jar_build::engine) const NAMED_JAR_MAX_ARGFILE_BYTES: usize = 1024 * 1024;

pub(in crate::jar_build::engine) const NAMED_JAR_MAX_RECEIPT_BYTES: usize = 2 * 1024 * 1024;

const NAMED_JAR_MAX_TREE_ENTRIES: usize = 32768;

const NAMED_JAR_MAX_TREE_DEPTH: usize = 32;

fn development_source_outputs_allowed(kind: &LoaderToolchainKind, catalog_owned: bool) -> bool {
    catalog_owned
        && matches!(
            kind,
            LoaderToolchainKind::ForgeGradleForge
                | LoaderToolchainKind::ForgeGradleNeoForgeGroup
                | LoaderToolchainKind::NeoGradleUserdev
        )
}

pub(in crate::jar_build::engine) fn validate_named_native_build_target(
    plan: &BuildPlan,
    target: BuildTarget,
) -> eyre::Result<()> {
    if target == BuildTarget::SourceOutputs
        && development_source_outputs_allowed(
            &plan.loader_toolchain.kind,
            plan.identity.is_catalog_owned(),
        )
    {
        return Ok(());
    }
    if matches!(target, BuildTarget::Run | BuildTarget::UnitTest)
        && plan.identity.is_catalog_owned()
    {
        return ensure_projection_client_plan(plan);
    }
    require_named_native_target(plan.identity.is_catalog_owned(), target)?;
    Ok(())
}

#[cfg(test)]
mod development_source_output_admission_tests {
    use super::*;

    #[test]
    fn only_catalog_forge_and_neoform_source_outputs_are_admitted() {
        for kind in [
            LoaderToolchainKind::ForgeGradleForge,
            LoaderToolchainKind::ForgeGradleNeoForgeGroup,
            LoaderToolchainKind::NeoGradleUserdev,
        ] {
            assert!(!development_source_outputs_allowed(&kind, false));
            assert!(development_source_outputs_allowed(&kind, true));
        }
    }
}

/// Validate the requested basename before generation or SDK/cache effects.
/// # Errors
/// Returns an error if the requested JAR filename is unsafe or conflicts with an existing output.
pub fn preflight_named_jar_output_name(output_name: Option<&str>) -> eyre::Result<()> {
    if let Some(name) = output_name {
        fresh_jar_output::validate_basename(name)?;
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn require_named_jar_path(path: &Path) -> eyre::Result<&str> {
    let text = require_specialsource_normal_absolute_path(path)?;
    let separator = if cfg!(windows) { ';' } else { ':' };
    eyre::ensure!(
        !text.contains(separator),
        "named Jar path contains a classpath separator"
    );
    Ok(text)
}

pub(in crate::jar_build::engine) fn capture_named_package_hash(
    path: &Path,
) -> eyre::Result<ContentHash> {
    capture_named_package_hash_with_empty(path, false)
}

pub(in crate::jar_build::engine) fn capture_named_mixin_hash(
    path: &Path,
) -> eyre::Result<ContentHash> {
    capture_named_package_hash_with_empty(path, true)
}

fn capture_named_package_hash_with_empty(
    path: &Path,
    empty_mixin: bool,
) -> eyre::Result<ContentHash> {
    require_named_jar_path(path)?;
    source_projection::checked_path::checked_directory(
        path.parent()
            .ok_or_else(|| eyre::eyre!("named Jar generated input has no parent"))?,
    )?;
    let metadata = fs::symlink_metadata(path)?;
    require_named_regular_file(path, &metadata)?;
    eyre::ensure!(
        (metadata.len() > 0 || empty_mixin) && metadata.len() <= SPECIALSOURCE_LOCAL_FILE_LIMIT,
        "named Jar generated input is empty outside the exact mixin role or exceeds its byte bound"
    );
    let bytes = read_named_authenticated_file(path, SPECIALSOURCE_LOCAL_FILE_LIMIT)?;
    eyre::ensure!(
        !bytes.is_empty() || empty_mixin,
        "named Jar generated input became empty"
    );
    Ok(ContentHash::from_bytes(
        &bytes,
        ContentHashAlgorithm::Blake3,
    ))
}

pub(in crate::jar_build::engine) fn named_jar_arguments(
    input: &Path,
    output: &Path,
    official: &Path,
    mixin: &Path,
) -> eyre::Result<Vec<String>> {
    Ok(vec![
        "--in-jar".to_owned(),
        require_named_jar_path(input)?.to_owned(),
        "--out-jar".to_owned(),
        require_named_jar_path(output)?.to_owned(),
        "--srg-in".to_owned(),
        require_named_jar_path(official)?.to_owned(),
        "--srg-in".to_owned(),
        require_named_jar_path(mixin)?.to_owned(),
        "--live".to_owned(),
    ])
}

pub(in crate::jar_build::engine) fn require_named_native_target(
    named: bool,
    target: BuildTarget,
) -> eyre::Result<()> {
    eyre::ensure!(
        !named || matches!(target, BuildTarget::Compile | BuildTarget::Jar),
        "catalog-owned native route refuses Run/SourceOutputs; NeoForm/JUnit/launch stay disabled"
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn named_package_cache_reuse_allowed(named: bool) -> bool {
    !named
}

pub(in crate::jar_build::engine) fn require_named_jar_cache_tree(root: &Path) -> eyre::Result<()> {
    require_named_jar_cache_tree_with_bounds(
        root,
        NAMED_JAR_MAX_TREE_ENTRIES,
        NAMED_JAR_MAX_TREE_DEPTH,
    )
}

pub(in crate::jar_build::engine) fn require_named_jar_cache_tree_with_bounds(
    root: &Path,
    max_entries: usize,
    max_depth: usize,
) -> eyre::Result<()> {
    eyre::ensure!(
        max_entries > 0
            && max_entries <= NAMED_JAR_MAX_TREE_ENTRIES
            && max_depth > 0
            && max_depth <= NAMED_JAR_MAX_TREE_DEPTH,
        "invalid named Jar cache scan bound"
    );
    let mut pending = vec![(root.to_path_buf(), 0_usize)];
    let mut entries = 0_usize;
    while let Some((directory, depth)) = pending.pop() {
        source_projection::checked_path::checked_directory(&directory)?;
        eyre::ensure!(
            depth <= max_depth,
            "named Jar cache tree exceeds depth bound"
        );
        for entry in fs::read_dir(&directory)? {
            entries += 1;
            eyre::ensure!(
                entries <= max_entries,
                "named Jar cache tree exceeds entry bound"
            );
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.is_dir() {
                source_projection::checked_path::checked_directory(&path)?;
                pending.push((path, depth + 1));
            } else {
                require_named_regular_file(&path, &metadata)?;
            }
        }
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn require_named_jar_invocation(
    args: &[String],
    input: &Path,
    output: &Path,
    official: &Path,
    mixin: &Path,
) -> eyre::Result<()> {
    eyre::ensure!(
        args == named_jar_arguments(input, output, official, mixin)?,
        "named Jar refuses changed effect argv"
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn require_named_generated_jar(
    allowed: &BTreeSet<PathBuf>,
    path: &Path,
) -> eyre::Result<()> {
    eyre::ensure!(
        allowed.contains(path),
        "named Jar refuses undeclared generated classpath JAR"
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn insert_named_jar_pin(
    pins: &mut BTreeMap<PathBuf, ContentHash>,
    path: PathBuf,
    hash: ContentHash,
) -> eyre::Result<()> {
    if let Some(existing) = pins.insert(path, hash) {
        eyre::ensure!(
            existing == hash,
            "named Jar has conflicting byte pins for one path"
        );
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn require_named_package_work_tree(
    cache_dir: &Path,
    relative: &str,
) -> eyre::Result<()> {
    eyre::ensure!(
        matches!(
            relative,
            "project/classes" | "project/resources" | "project/staged-resources"
        ),
        "named Jar work path is not a declared mutable project directory"
    );
    // Derived preparation belongs to the selected shared cache root. The
    // final JAR is still checked separately against the projection owner.
    source_projection::native_project_target::inspect_cache_ancestors(cache_dir, relative)?;
    let path = cache_dir.join(relative);
    if path.exists() {
        require_named_jar_cache_tree(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod named_jar_shared_cache_path_tests {
    use super::*;

    #[test]
    fn preparation_under_shared_cache_is_independent_of_projection_directory() {
        let fixture = tempfile::tempdir().unwrap();
        let cache = fixture.path().join("sfm-toolchain-data/projects/key");
        let classes = cache.join("project/classes");
        fs::create_dir_all(&classes).unwrap();
        fs::write(classes.join("Example.class"), b"class bytes").unwrap();
        require_named_package_work_tree(&cache, "project/classes").unwrap();
        require_named_package_work_tree(&cache, "project/resources").unwrap();
        let shared_input = cache.join("project/development.jar");
        require_named_jar_output_path(&cache, &shared_input).unwrap();
        let projection = fixture.path().join("platform/minecraft/projections/plain");
        fs::create_dir_all(&projection).unwrap();
        assert!(require_named_jar_output_path(&projection, &shared_input).is_err());
    }

    #[test]
    fn undeclared_mutable_work_path_is_rejected() {
        let fixture = tempfile::tempdir().unwrap();
        let error = require_named_package_work_tree(fixture.path(), "../outside").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("not a declared mutable project directory")
        );
    }
}
