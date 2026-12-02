use crate::jar_build::engine::BuildProjectIdentity;
#[cfg(test)]
use crate::jar_build::engine::prepare_catalog_identity;
use crate::source_projection;
use eyre::Result;
#[cfg(test)]
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

pub(super) fn prepare_named_project_cache(
    target: &BuildProjectIdentity,
    isolated_label: Option<&str>,
) -> Result<PathBuf> {
    let project = target.minecraft_dir();
    let relative = isolated_project_cache_key("build/sfm-native", isolated_label)?;
    source_projection::native_project_target::inspect_cache_ancestors(&project, &relative)?;
    let destination = project.join(&relative);
    fs::create_dir_all(&destination)?;
    Ok(destination)
}

fn isolated_project_cache_key(base: &str, label: Option<&str>) -> Result<String> {
    let Some(label) = label else {
        return Ok(base.to_owned());
    };
    eyre::ensure!(
        !label.is_empty()
            && label.len() <= 64
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "isolated project cache label must be 1-64 ASCII letters, digits, '-' or '_'"
    );
    Ok(format!("{base}/isolated-{label}"))
}

#[test]
fn isolated_project_cache_key_is_stable_and_separate() -> Result<()> {
    let base = "build/sfm-native";
    assert_eq!(isolated_project_cache_key(base, None)?, base);
    let first = isolated_project_cache_key(base, Some("empty_build_1"))?;
    assert_eq!(
        first,
        isolated_project_cache_key(base, Some("empty_build_1"))?
    );
    assert_ne!(first, base);
    assert_ne!(
        first,
        isolated_project_cache_key(base, Some("empty_build_2"))?
    );
    for invalid in ["", "../escape", "with space", "é"] {
        drop(isolated_project_cache_key(base, Some(invalid)).unwrap_err());
    }
    drop(isolated_project_cache_key(base, Some(&"x".repeat(65))).unwrap_err());
    Ok(())
}

#[test]
fn per_projection_native_cache_survives_sfm_edits_and_supports_isolation() -> Result<()> {
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::core_inputs::CORE_ROOT;
    use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
    use crate::source_projection::manifestation::RenderedProjection;
    use crate::source_projection::manifestation::manifest_selected;
    use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;

    let mut fixture = Fixture::new_for_target("1.20.3");
    fixture.set_project_file_for(
        "1.20.3",
        "sfm-toolchain.lock.json",
        "sfm-toolchain.lock.json",
        projected_test_lock("1.20.3", 4),
        false,
    )?;
    let key = Fixture::key(5, "release");
    fixture.publish(&key);
    let original = fixture.collect(&key)?.check_current()?;
    let project_root = dunce::canonicalize(original.project_root())?;
    let identity = prepare_catalog_identity(original, NATIVE_DEPENDENCY_PROFILE)?;
    let preparation = identity.catalog_target().unwrap().cache_identity.clone();
    let before = prepare_named_project_cache(&identity, None)?;
    assert_eq!(before, project_root.join("build/sfm-native"));
    drop(identity);
    fs::write(
        fixture
            .repository()
            .join(CORE_ROOT)
            .join("src/main/java/Shared.java"),
        b"package proof;\nclass Shared { int edited; }\n",
    )?;
    let collected = fixture.collect(&key)?;
    let repository = dunce::canonicalize(fixture.repository())?;
    let output = project_root.join("src/main/java/Shared.java");
    let relative = output
        .strip_prefix(&repository)?
        .to_str()
        .expect("fixture path is Unicode")
        .replace('\\', "/");
    let rendered = RenderedProjection {
        key: key.clone(),
        root: project_root.clone(),
        artifacts: collected.artifacts().clone(),
        removed: BTreeSet::new(),
    };
    let report = manifest_selected(
        &repository,
        &[rendered],
        &Some(Some(relative.clone())),
        false,
    )?;
    assert_eq!(report.changed, vec![relative]);
    let changed = prepare_catalog_identity(collected.check_current()?, NATIVE_DEPENDENCY_PROFILE)?;
    assert_ne!(
        changed.catalog_target().unwrap().cache_identity,
        preparation
    );
    assert_eq!(prepare_named_project_cache(&changed, None)?, before);
    assert_eq!(
        prepare_named_project_cache(&changed, Some("probe_1"))?,
        project_root.join("build/sfm-native/isolated-probe_1")
    );
    Ok(())
}

#[test]
fn per_projection_native_caches_separate_two_projections_of_the_same_minecraft_version()
-> Result<()> {
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::core_catalog::CoreCatalog;
    use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
    use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
    use crate::source_projection::projection_definitions::CATALOG_PATH;

    let mut fixture = Fixture::new_for_target("1.20.3");
    fixture.set_project_file_for(
        "1.20.3",
        "sfm-toolchain.lock.json",
        "sfm-toolchain.lock.json",
        projected_test_lock("1.20.3", 4),
        false,
    )?;
    let key = Fixture::key(5, "release");
    fixture.publish(&key);
    let original = prepare_catalog_identity(
        fixture.collect(&key)?.check_current()?,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    let before = prepare_named_project_cache(&original, None)?;
    let mut loaded = CoreCatalog::load(fixture.repository(), fixture.repository())?;
    let entry = loaded
        .catalog
        .0
        .get(&key)
        .expect("original fixture entry")
        .clone();
    let alternate = "published/alternate/same-minecraft";
    loaded.catalog.0.insert(alternate.to_owned(), entry);
    fs::write(
        fixture.repository().join(CATALOG_PATH),
        loaded.to_document_json()?,
    )?;
    fixture.publish(alternate);
    let alternate = prepare_catalog_identity(
        fixture.collect(alternate)?.check_current()?,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    assert_ne!(alternate.minecraft_dir(), original.minecraft_dir());
    assert_eq!(
        alternate.catalog_target().unwrap().receipt.target_id,
        original.catalog_target().unwrap().receipt.target_id
    );
    let alternate_cache = prepare_named_project_cache(&alternate, None)?;
    assert_ne!(alternate_cache, before);
    assert_eq!(
        alternate_cache,
        alternate.minecraft_dir().join("build/sfm-native")
    );
    Ok(())
}
