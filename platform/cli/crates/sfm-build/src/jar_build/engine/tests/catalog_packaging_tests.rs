use super::fixtures::catalog_release_packaging_fixture_plan;
use super::fixtures::catalog_release_packaging_properties;
use super::fixtures::catalog_release_packaging_resource_context;
use super::fixtures::minimal_plan_for_paths;
use crate::branch_targets::MinecraftVersion;
use crate::jar_build::engine;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use std::fs;
use std::io::Read;
use std::path::PathBuf;

#[test]
fn catalog_release_packaging_rejects_two_sources_for_one_owned_resource() -> eyre::Result<()> {
    use crate::source_projection::core_inputs::CORE_ROOT;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
    let mut fixture = Fixture::new_for_target("1.20");
    let slot = SUPPORTED_TARGETS
        .iter()
        .position(|(candidate, _)| *candidate == "1.20")
        .unwrap();
    let output = "src/main/resources/assets/sfm/grammar/already-owned.g4";
    let bytes = b"ordinary owned grammar resource\n";
    fixture.set_project_file_for("1.20", output, output, bytes, false)?;
    let key = Fixture::key(slot, "release");
    assert_eq!(
        fixture.collect(&key)?.artifacts()[output].output_bytes,
        bytes
    );
    let conflicting = format!("{{% project_file_path_if targets.mc_1_20 '{output}' %}}\n");
    fs::write(
        fixture
            .repository()
            .join(CORE_ROOT)
            .join("duplicate-grammar.g4"),
        conflicting,
    )?;
    drop(fixture.collect(&key).unwrap_err());
    Ok(())
}

#[test]
fn catalog_release_packaging_four_exact_titles_use_checked_metadata_not_key_names()
-> eyre::Result<()> {
    for (target, title) in [
        ("1.19.2", "sfm-1.19.2"),
        ("1.19.4", "sfm-1.19.4"),
        ("1.20", "sfm-1.20"),
        ("1.20.1", "sfm-1.20.1"),
    ] {
        let (_fixture, plan) = catalog_release_packaging_fixture_plan(target, "release")?;
        let context = catalog_release_packaging_resource_context(&plan);
        let project = plan.catalog_project().unwrap();
        assert!(
            project
                .receipt()
                .projection_key
                .starts_with("published/nested/slot-")
        );
        let policy = engine::checked_catalog_release_packaging_policy(&plan)?.unwrap();
        assert_eq!(policy.implementation_title, title);
        assert!(!engine::stage_synthesized_antlr_grammar_resources(Some(
            policy
        )));
        let manifest = engine::build_project_manifest(&context)?;
        assert!(manifest.contains(&format!("Implementation-Title: {title}\r\n")));
        assert!(manifest.contains("Implementation-Version: 4.34.0\r\n"));
        assert!(manifest.contains("MixinConfigs: sfm.mixins.json\r\n"));
        assert!(manifest.ends_with("\r\n\r\n"));
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_direct_stage_omits_only_extra_raw_grammar_and_keeps_owned_roots()
-> eyre::Result<()> {
    for target in ["1.19.2", "1.19.4", "1.20", "1.20.1"] {
        let (_fixture, plan) = catalog_release_packaging_fixture_plan(target, "release")?;
        let context = catalog_release_packaging_resource_context(&plan);
        let javac = plan.cache_dir.join("project/resources");
        fs::create_dir_all(&javac)?;
        fs::write(
            javac.join("sfm.refmap.json"),
            b"{\"fixture\":\"processor output\"}\n",
        )?;
        let output = plan.cache_dir.join("project/staged-resources");
        engine::stage_project_resources(&context, &output, &javac)?;
        assert_eq!(fs::read(output.join("fixture.bin"))?, [0, 255, 13, 10]);
        assert_eq!(
            fs::read(output.join("fixture.json"))?,
            b"{\"fixture\":true}\n"
        );
        assert_eq!(
            fs::read(output.join("sfm.refmap.json"))?,
            b"{\"fixture\":\"processor output\"}\n",
        );
        assert_eq!(
            fs::read(output.join("assets/sfm/grammar/already-owned.g4"))?,
            b"this is an explicitly owned ordinary resource, not synthesized grammar\n",
        );
        assert!(
            !output
                .join("assets/sfm/grammar/fixture/fixture.g4")
                .exists()
        );
        assert_eq!(
            fs::read(plan.minecraft_dir.join("src/main/antlr/fixture/Fixture.g4"))?,
            b"grammar Fixture; value: EOF;\n",
        );
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_direct_development_jar_writes_exact_title_and_resource_payloads()
-> eyre::Result<()> {
    let (_fixture, plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    let context = catalog_release_packaging_resource_context(&plan);
    let classes = plan.cache_dir.join("project/classes");
    let resources = plan.cache_dir.join("project/resources");
    fs::create_dir_all(&classes)?;
    fs::create_dir_all(&resources)?;
    fs::write(
        classes.join("Example.class"),
        b"literal test class entry, not a compiled producer",
    )?;
    fs::write(resources.join("owned-resource.bin"), [0, 255, 13, 10])?;
    let output = plan.cache_dir.join("project/dev.jar");
    engine::write_project_development_jar(&context, &classes, &resources, &output)?;
    let mut archive = zip::ZipArchive::new(fs::File::open(&output)?)?;
    assert_eq!(archive.len(), 3);
    let mut manifest = String::new();
    Read::read_to_string(&mut archive.by_name("META-INF/MANIFEST.MF")?, &mut manifest)?;
    assert!(manifest.contains("Implementation-Title: sfm-1.20\r\n"));
    let mut resource = Vec::new();
    Read::read_to_end(&mut archive.by_name("owned-resource.bin")?, &mut resource)?;
    assert_eq!(resource, [0, 255, 13, 10]);
    // Packaging fixture payloads do not authenticate class/map/processor producers.
    Ok(())
}

#[test]
fn catalog_release_packaging_named_development_retains_default_title_and_grammar()
-> eyre::Result<()> {
    for target in ["1.19.2", "1.19.4", "1.20", "1.20.1"] {
        let (_fixture, plan) = catalog_release_packaging_fixture_plan(target, "dev")?;
        let context = catalog_release_packaging_resource_context(&plan);
        assert!(engine::checked_catalog_release_packaging_policy(&plan)?.is_none());
        assert_eq!(
            engine::project_manifest_implementation_title(&context)?,
            "sfm"
        );
        assert!(engine::stage_synthesized_antlr_grammar_resources(None));
        let output = plan.cache_dir.join("project/staged-resources");
        engine::stage_project_resources(&context, &output, &plan.cache_dir.join("empty-javac"))?;
        assert_eq!(
            fs::read(output.join("assets/sfm/grammar/fixture/fixture.g4"))?,
            b"grammar Fixture; value: EOF;\n",
        );
        assert!(
            engine::build_project_manifest(&context)?.contains("Implementation-Title: sfm\r\n")
        );
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_legacy_preserves_title_fallback_and_grammar_staging()
-> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    plan.worktree_path = Some(temporary.path().join("legacy-custom-name"));
    plan.properties = catalog_release_packaging_properties("1.19.2");
    let grammar = plan.minecraft_dir.join("src/main/antlr/Mixed/Case.g4");
    fs::create_dir_all(grammar.parent().unwrap())?;
    fs::write(&grammar, b"literal original legacy staging bytes\n")?;
    let context = catalog_release_packaging_resource_context(&plan);
    assert!(engine::checked_catalog_release_packaging_policy(&plan)?.is_none());
    assert_eq!(
        engine::project_manifest_implementation_title(&context)?,
        "sfm-legacy-custom-name"
    );
    let output = plan.cache_dir.join("project/staged-resources");
    engine::stage_project_resources(&context, &output, &plan.cache_dir.join("empty-javac"))?;
    assert_eq!(
        fs::read(output.join("assets/sfm/grammar/mixed/case.g4"))?,
        b"literal original legacy staging bytes\n"
    );
    assert!(
        engine::build_project_manifest(&context)?
            .contains("Implementation-Title: sfm-legacy-custom-name\r\n")
    );
    Ok(())
}

#[test]
fn catalog_release_packaging_ten_legacy_manifest_titles_and_loader_attributes_remain_original()
-> eyre::Result<()> {
    for (target, actual, title, neo_gradle) in [
        ("1.19.2", "1.19.2", "sfm-1.19.2", false),
        ("1.19.4", "1.19.4", "sfm-1.19.4", false),
        ("1.20", "1.20", "sfm-1.20", false),
        ("1.20.1", "1.20.1", "sfm-1.20.1", false),
        ("1.20.2", "1.20.2", "sfm-1.20.2", true),
        ("1.20.3", "1.20.3", "sfm-1.20.3", true),
        ("1.20.4", "1.20.4", "sfm-1.20.4", true),
        ("1.21.0", "1.21", "sfm-1.21.0", true),
        ("1.21.1", "1.21.1", "sfm-1.21.1", true),
        ("26.1.2", "26.1.2", "sfm-26.1.2", true),
    ] {
        let mut plan = minimal_plan_for_paths();
        plan.worktree_path = Some(PathBuf::from("example/current-checkout").join(target));
        plan.minecraft_version = MinecraftVersion::parse(actual)?;
        plan.properties = catalog_release_packaging_properties(actual);
        plan.loader_toolchain.kind = if neo_gradle {
            LoaderToolchainKind::NeoGradleUserdev
        } else if target == "1.20.1" {
            LoaderToolchainKind::ForgeGradleNeoForgeGroup
        } else {
            LoaderToolchainKind::ForgeGradleForge
        };
        let context = catalog_release_packaging_resource_context(&plan);
        assert!(engine::checked_catalog_release_packaging_policy(&plan)?.is_none());
        assert_eq!(
            engine::project_manifest_implementation_title(&context)?,
            title
        );
        let manifest = engine::build_project_manifest(&context)?;
        assert!(manifest.contains(&format!("Implementation-Title: {title}\r\n")));
        assert_eq!(
            manifest.contains("MixinConfigs: sfm.mixins.json\r\n"),
            !neo_gradle
        );
    }
    Ok(())
}

#[test]
fn catalog_release_packaging_receipt_and_property_mismatches_refuse() -> eyre::Result<()> {
    let (_fixture, mut plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    for (key, bad) in [("minecraft_version", "1.20.1"), ("mod_version", "4.34.1")] {
        let original = plan.properties.clone();
        plan.properties.insert(key.to_owned(), bad.to_owned());
        drop(engine::checked_catalog_release_packaging_policy(&plan).unwrap_err());
        plan.properties.remove(key);
        drop(engine::checked_catalog_release_packaging_policy(&plan).unwrap_err());
        plan.properties = original;
    }
    plan.minecraft_version = MinecraftVersion::parse("1.20.1")?;
    drop(engine::checked_catalog_release_packaging_policy(&plan).unwrap_err());
    Ok(())
}

#[test]
fn catalog_release_packaging_refuses_before_stage_reset_or_development_jar_creation()
-> eyre::Result<()> {
    let (_fixture, mut plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    plan.properties
        .insert("mod_version".to_owned(), "4.34.1".to_owned());
    let output = plan.cache_dir.join("project/staged-resources");
    fs::create_dir_all(&output)?;
    fs::write(
        output.join("retained.bin"),
        b"older test-only staging evidence",
    )?;
    let classes = plan.cache_dir.join("project/classes");
    let resources = plan.cache_dir.join("project/resources");
    let jar = plan.cache_dir.join("project/dev.jar");
    let context = catalog_release_packaging_resource_context(&plan);
    assert!(engine::stage_project_resources(&context, &output, &resources).is_err());
    assert_eq!(
        fs::read(output.join("retained.bin"))?,
        b"older test-only staging evidence"
    );
    assert!(engine::write_project_development_jar(&context, &classes, &resources, &jar).is_err());
    assert!(!jar.exists());
    assert!(!classes.exists() && !resources.exists());
    Ok(())
}

#[test]
fn catalog_release_packaging_stale_real_owned_input_refuses_before_output_reset() -> eyre::Result<()>
{
    let (_fixture, plan) = catalog_release_packaging_fixture_plan("1.20", "release")?;
    let output = plan.cache_dir.join("project/staged-resources");
    fs::create_dir_all(&output)?;
    fs::write(
        output.join("retained.bin"),
        b"retain prior test-only evidence",
    )?;
    fs::write(
        plan.minecraft_dir.join("src/main/resources/fixture.bin"),
        b"changed owned resource",
    )?;
    let context = catalog_release_packaging_resource_context(&plan);
    assert!(
        engine::stage_project_resources(&context, &output, &plan.cache_dir.join("empty-javac"))
            .is_err()
    );
    assert_eq!(
        fs::read(output.join("retained.bin"))?,
        b"retain prior test-only evidence"
    );
    Ok(())
}
