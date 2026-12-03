use super::super::super::JavaSourceRootKind;
use super::super::branch_workspace::collect_catalog_roots;
use super::super::branch_workspace::ensure_legacy_analysis_worktree;
use super::super::catalog_roots::declared_source_set_outputs;
use super::super::java_source_workspace::JavaSourceWorkspace;
use super::super::source_inventory::deduplicate_files;
use super::named_projects::write_named_workspace_fixture;
use super::named_projects::write_workspace_catalog;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::java_source_catalog::CatalogJavaSourceRootKind;
use crate::java_source_catalog::JavaBuildSourceGroup;
use crate::java_source_catalog::JavaSourceCatalog;
use crate::java_source_catalog::JavaSourceRootDeclaration;
use crate::java_source_catalog::JavaSourceSetDeclaration;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn java_analysis_workspace_discovers_new_catalog_roots_deterministically() {
    const SOURCE_SETS: &[JavaSourceSetDeclaration] = &[JavaSourceSetDeclaration {
        id: "main",
        visible_source_sets: &["main"],
    }];
    const SOURCE_ROOTS: &[JavaSourceRootDeclaration] = &[
        JavaSourceRootDeclaration {
            id: "declared-main",
            source_set: "main",
            minecraft_relative_path: "src/main/java",
            kind: CatalogJavaSourceRootKind::Declared,
            build_group: Some(JavaBuildSourceGroup::Main),
            honors_source_excludes: true,
        },
        JavaSourceRootDeclaration {
            id: "generated-example-main",
            source_set: "main",
            minecraft_relative_path: "build/generated/example/main",
            kind: CatalogJavaSourceRootKind::Generated,
            build_group: Some(JavaBuildSourceGroup::Main),
            honors_source_excludes: false,
        },
    ];
    const CATALOG: JavaSourceCatalog = JavaSourceCatalog {
        source_sets: SOURCE_SETS,
        roots: SOURCE_ROOTS,
    };

    let directory = tempfile::tempdir().expect("temporary catalog workspace");
    let worktree = directory.path();
    let minecraft_dir = worktree.join("platform/minecraft");
    let declared = minecraft_dir.join("src/main/java/example");
    let generated = minecraft_dir.join("build/generated/example/main/example");
    fs::create_dir_all(&declared).expect("declared root");
    fs::create_dir_all(&generated).expect("generated root");
    fs::write(declared.join("Z.java"), "package example; class Z {}").expect("declared source");
    fs::write(declared.join("Skip.java"), "package example; class Skip {}")
        .expect("excluded source");
    fs::write(generated.join("A.java"), "package example; class A {}").expect("generated source");

    let excludes = BTreeMap::from([("main".to_owned(), vec!["example/Skip.java".to_owned()])]);
    let mut roots = Vec::new();
    let mut root_authorities = Vec::new();
    let mut files = Vec::new();
    collect_catalog_roots(
        CATALOG,
        &minecraft_dir,
        worktree,
        &excludes,
        &mut roots,
        &mut root_authorities,
        &mut files,
    )
    .expect("catalog roots should be collected");
    deduplicate_files(&mut files).expect("catalog inventory should be deterministic");

    assert_eq!(
        roots
            .iter()
            .map(|root| root.id.as_str())
            .collect::<Vec<_>>(),
        ["declared-main", "generated-example-main"]
    );
    assert_eq!(
        files
            .iter()
            .map(|file| file.report_path.as_str())
            .collect::<Vec<_>>(),
        [
            "platform/minecraft/build/generated/example/main/example/A.java",
            "platform/minecraft/src/main/java/example/Z.java",
        ]
    );
    assert_eq!(
        declared_source_set_outputs(CATALOG)[0].visible_source_sets,
        ["main"]
    );
    assert_eq!(
        CATALOG
            .build_roots(JavaBuildSourceGroup::Main)
            .map(|root| root.id)
            .collect::<Vec<_>>(),
        ["declared-main", "generated-example-main"]
    );
}

#[test]
fn java_analysis_workspace_inventory_covers_declared_source_sets() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary
        .path()
        .join("platform/minecraft/projections/fixture");
    write_workspace_catalog(
        temporary.path(),
        "fixture",
        "1.19.2",
        ProjectionEnvironment::Release,
        false,
    )
    .unwrap();
    write_named_workspace_fixture(&root, "1.19.2", "17").unwrap();
    for set in ["gametest", "datagen", "test"] {
        let directory = root.join(format!("src/{set}/java/example"));
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join("Example.java"),
            "package example; class Example {}\n",
        )
        .unwrap();
    }
    let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
        &MinecraftToolchainEnvironment::default(),
        &root,
        &temporary.path().join("jdk-cache"),
        &temporary.path().join("source-cache"),
        None,
    )
    .unwrap();
    assert_eq!(workspace.context.branch, "project:fixture");
    let sets = workspace
        .context
        .source_sets
        .iter()
        .map(|source_set| source_set.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        sets,
        [
            "datagen",
            "gametest",
            "generated",
            "jdk:java-17",
            "main",
            "test"
        ]
    );
    for expected in ["main", "gametest", "datagen", "test"] {
        assert!(
            workspace
                .files
                .iter()
                .any(|file| file.source_set == expected),
            "expected at least one {expected} Java source"
        );
    }
    assert_eq!(workspace.classpath_entries.len(), 0);
    assert!(
        workspace
            .context
            .source_roots
            .iter()
            .any(|root| root.id == "generated-antlr-main")
    );
    assert!(workspace.context.source_roots.iter().any(|root| {
        root.kind == JavaSourceRootKind::Jdk && root.source_set == "jdk:java-17" && !root.exists
    }));
    assert!(
        workspace
            .files
            .windows(2)
            .all(|pair| pair[0].report_path <= pair[1].report_path)
    );
}
#[test]
fn branch_analysis_refuses_catalog_worktree_even_with_a_flat_source_tree() -> eyre::Result<()> {
    let directory = tempfile::tempdir()?;
    let catalog = directory.path().join(CATALOG_PATH);
    fs::create_dir_all(catalog.parent().unwrap())?;
    fs::create_dir_all(directory.path().join("platform/minecraft/src/main/java"))?;
    ensure_legacy_analysis_worktree(directory.path())?;
    fs::write(catalog, "malformed catalog still marks current ownership")?;
    let error = ensure_legacy_analysis_worktree(directory.path()).unwrap_err();
    assert!(error.to_string().contains("--project-root"));
    Ok(())
}
