use super::classfile_stub_sources::promote_materialized_classfile_stub_source;
use super::classfile_stub_sources::reusable_managed_stub_preflight;
use super::held_platform_source_roots::ensure_platform_sources_unchanged;
use super::held_platform_source_roots::hold_platform_source_roots;
use super::index_source_preflight::managed_source_roots;
use sfm_build::dependency_classfile_stubs::MINECRAFT_CLASSFILE_STUB_PROVIDER_ID;
use sfm_build::dependency_inventory::SourceStatus;
use sfm_build::dependency_sources::SearchableSourceRoot;
use sfm_build::dependency_sources::SourceComponentPreflight;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderPreflight;
use sfm_build::dependency_sources::UnavailableSource;
use sfm_build::source_provider::SourceProviderKind;
use sfm_core::paths::CacheHome;
use std::fs;
use std::path::PathBuf;

#[test]
fn materialized_classfile_stubs_do_not_request_legacy_platform_acquisition() {
    let target = "minecraft/classpath-type-stubs";
    let provider_id = "version-json-classfile-type-stubs";
    let missing = SourceProviderPreflight {
        id: provider_id.to_owned(),
        kind: SourceProviderKind::PlatformPipeline,
        priority: 0,
        status: SourceStatus::Missing,
        searchable_roots: Vec::new(),
        unavailable_reason: Some("missing".to_owned()),
    };
    let mut preflight = SourcePreflight::default();
    preflight.components.push(SourceComponentPreflight {
        target: target.to_owned(),
        status: SourceStatus::Missing,
        preferred_provider: Some(missing.clone()),
        providers: vec![missing],
    });
    preflight.missing.push(UnavailableSource {
        target: target.to_owned(),
        identity: format!("{target}/{provider_id}"),
        reason: "missing".to_owned(),
        acquirable: true,
    });
    let tree = PathBuf::from("stubs.filetree");
    promote_materialized_classfile_stub_source(&mut preflight, target, provider_id, tree.clone())
        .unwrap();
    assert_eq!(preflight.missing.len(), 0);
    assert_eq!(preflight.components[0].status, SourceStatus::Acquired);
    assert_eq!(
        preflight.components[0].providers[0].status,
        SourceStatus::Acquired
    );
    assert_eq!(preflight.roots[0].root, tree);
    assert_eq!(preflight.roots[0].identity, target);
}

#[test]
fn managed_index_receipts_exclude_private_and_parent_traversal_roots() {
    let directory = tempfile::tempdir().expect("roots");
    let cache_home = CacheHome(directory.path().join("managed"));
    let mut preflight = SourcePreflight::default();
    preflight.roots.push(SearchableSourceRoot {
        identity: "minecraft/main".to_owned(),
        provider_id: "platform".to_owned(),
        root: cache_home.0.join("source.filetree"),
    });
    assert!(managed_source_roots(&preflight, &cache_home));
    preflight.roots[0].root = directory.path().join("private/source.filetree");
    assert!(!managed_source_roots(&preflight, &cache_home));
    preflight.roots[0].root = cache_home.0.join("../private/source.filetree");
    assert!(!managed_source_roots(&preflight, &cache_home));
}

#[test]
fn post_stub_preflight_reuse_requires_managed_ready_stubs_and_no_pending_acquisition() {
    let directory = tempfile::tempdir().expect("roots");
    let cache_home = CacheHome(directory.path().join("managed"));
    let target = "minecraft/classpath-type-stubs";
    let mut preflight = SourcePreflight::default();
    preflight.roots.push(SearchableSourceRoot {
        identity: target.to_owned(),
        provider_id: MINECRAFT_CLASSFILE_STUB_PROVIDER_ID.to_owned(),
        root: cache_home.0.join("stubs.filetree"),
    });
    assert!(reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        true,
    ));
    assert!(!reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        false,
    ));

    preflight.missing.push(UnavailableSource {
        target: "new/source".to_owned(),
        identity: "new/source/provider".to_owned(),
        reason: "pending".to_owned(),
        acquirable: true,
    });
    assert!(!reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        true,
    ));
    preflight.missing.clear();
    preflight.missing.push(UnavailableSource {
        target: "locked/synthetic".to_owned(),
        identity: "locked/synthetic/provider".to_owned(),
        reason: "missing locked source".to_owned(),
        acquirable: false,
    });
    assert!(!reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        true,
    ));
    preflight.missing.clear();
    preflight.components.push(SourceComponentPreflight {
        target: "undeclared/source".to_owned(),
        status: SourceStatus::NoneDeclared,
        preferred_provider: None,
        providers: Vec::new(),
    });
    preflight.missing.push(UnavailableSource {
        target: "undeclared/source".to_owned(),
        identity: "undeclared/source".to_owned(),
        reason: "no source providers are configured".to_owned(),
        acquirable: false,
    });
    assert!(reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        true,
    ));

    preflight.roots[0].root = directory.path().join("private/stubs.filetree");
    assert!(!reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        true,
    ));
    preflight.roots.clear();
    assert!(!reusable_managed_stub_preflight(
        &preflight,
        &cache_home,
        target,
        true,
    ));
}

#[test]
fn catalog_source_reader_holds_nested_directories_until_index_publication() {
    let temporary = tempfile::tempdir().unwrap();
    let tree = temporary.path().join("platform.filetree");
    fs::create_dir_all(tree.join("src")).unwrap();
    fs::write(tree.join("src/Example.java"), b"class Example {}").unwrap();
    let selected = SourceProviderPreflight {
        id: "minecraft-pipeline".to_owned(),
        kind: SourceProviderKind::PlatformPipeline,
        priority: 0,
        status: SourceStatus::Acquired,
        searchable_roots: vec![tree.clone()],
        unavailable_reason: None,
    };
    let mut original = SourcePreflight::default();
    original.components.push(SourceComponentPreflight {
        target: "minecraft/client".to_owned(),
        status: SourceStatus::Acquired,
        preferred_provider: Some(selected.clone()),
        providers: vec![selected],
    });
    let mut held = hold_platform_source_roots(&original).unwrap();
    held.recheck().unwrap();
    let moved = temporary.path().join("moved");
    let rename = fs::rename(tree.join("src"), &moved);
    #[cfg(windows)]
    assert!(rename.is_err(), "nested source directory was not held");
    #[cfg(unix)]
    {
        rename.unwrap();
        assert!(held.recheck().is_err());
    }
    let mut stale = original.components[0].providers[0].clone();
    stale.status = SourceStatus::Missing;
    let mut changed = SourcePreflight::default();
    changed.components.push(SourceComponentPreflight {
        target: "minecraft/client".to_owned(),
        status: SourceStatus::Missing,
        preferred_provider: Some(stale.clone()),
        providers: vec![stale],
    });
    assert!(ensure_platform_sources_unchanged(&original, &changed).is_err());
    drop(held);
}
