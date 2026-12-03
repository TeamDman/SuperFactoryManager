use super::fixtures::minimal_plan_for_paths;
use crate::cancellation::CancellationToken;
#[cfg(target_os = "linux")]
use crate::jar_build;
use crate::jar_build::engine;
use crate::jar_build::engine::ExecutionContext;
use crate::jar_build::engine::is_excluded_source;
#[cfg(target_os = "linux")]
use sfm_core::hash::ContentHash;
#[cfg(target_os = "linux")]
use sfm_core::hash::ContentHashAlgorithm;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::slice;

#[test]
fn source_excludes_match_files_and_directories() {
    let excludes = vec![
        "ca/teamdman/sfm/common/compat/SFMMekanismCompat.java".to_string(),
        "ca/teamdman/sfm/common/program/linting/compat/mekanism".to_string(),
        "ca/teamdman/sfm/generated/**".to_string(),
    ];

    assert!(is_excluded_source(
        "ca/teamdman/sfm/common/compat/SFMMekanismCompat.java",
        &excludes
    ));
    assert!(is_excluded_source(
        "ca/teamdman/sfm/common/program/linting/compat/mekanism/MekanismSidednessProgramLinter.java",
        &excludes
    ));
    assert!(is_excluded_source(
        "ca/teamdman/sfm/generated/Generated.java",
        &excludes
    ));
    assert!(!is_excluded_source(
        "ca/teamdman/sfm/common/program/linting/compat/other/Other.java",
        &excludes
    ));
}

#[test]
fn main_compilation_cache_reuses_complete_outputs_and_rejects_missing_class() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let classes = plan.cache_dir.join("project/classes");
    let required_class = engine::required_main_class_output(&classes);
    let refmap = plan.cache_dir.join("project/resources/sfm.refmap.json");
    let state = plan.cache_dir.join("project/javac-main.inputs.sha1");
    fs::create_dir_all(required_class.parent().unwrap())?;
    fs::create_dir_all(refmap.parent().unwrap())?;
    fs::write(&required_class, b"compiled SFM class")?;
    fs::write(classes.join("Other.class"), b"another compiled class")?;
    fs::write(&refmap, b"{}")?;
    fs::write(&state, b"matching-inputs")?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(engine::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    fs::remove_file(&required_class)?;
    assert!(classes.join("Other.class").is_file());
    assert!(!engine::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    Ok(())
}

#[test]
fn main_compilation_cache_rejects_changed_inputs_missing_refmap_and_refresh() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let classes = plan.cache_dir.join("project/classes");
    let required_class = engine::required_main_class_output(&classes);
    let refmap = plan.cache_dir.join("project/resources/sfm.refmap.json");
    let state = plan.cache_dir.join("project/javac-main.inputs.sha1");
    fs::create_dir_all(required_class.parent().unwrap())?;
    fs::create_dir_all(refmap.parent().unwrap())?;
    fs::write(&required_class, b"compiled SFM class")?;
    fs::write(&refmap, b"{}")?;
    fs::write(&state, b"matching-inputs")?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(!engine::main_compilation_cache_matches(
        &context,
        &state,
        "changed-inputs",
        &classes,
        &refmap,
    )?);
    fs::remove_file(&refmap)?;
    assert!(!engine::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    fs::write(&refmap, b"{}")?;
    plan.refresh = true;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(!engine::main_compilation_cache_matches(
        &context,
        &state,
        "matching-inputs",
        &classes,
        &refmap,
    )?);
    Ok(())
}

#[test]
fn strict_compilation_fingerprint_uses_bound_bytes_and_selected_jvm_image() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    fs::create_dir_all(&plan.cache_dir)?;
    let first = plan.cache_dir.join("first.jar");
    let second = plan.cache_dir.join("second.jar");
    fs::write(&first, b"selected dependency")?;
    fs::write(&second, b"selected dependency")?;
    // Isolated hashing context: a synthetic identity never authorizes a JVM.
    let mut context = ExecutionContext::new(&plan, CancellationToken::new())?;
    context.verify_compilation_outputs = true;
    context.compiler_image_identity = Some("synthetic-image-a".to_owned());
    context.held_neoform_compile_jar = Some(&first);
    let a = engine::input_fingerprint(&context, "javac-main", slice::from_ref(&first), &[])?;
    context.held_neoform_compile_jar = Some(&second);
    let b = engine::input_fingerprint(&context, "javac-main", slice::from_ref(&second), &[])?;
    assert_eq!(
        a, b,
        "Invocation path alone must not rebuild identical dependencies"
    );
    context.compiler_image_identity = Some("synthetic-image-b".to_owned());
    assert_ne!(
        a,
        engine::input_fingerprint(&context, "javac-main", slice::from_ref(&second), &[])?
    );
    context.compiler_image_identity = Some("synthetic-image-a".to_owned());
    fs::write(&second, b"changed! dependency")?;
    assert_ne!(
        a,
        engine::input_fingerprint(&context, "javac-main", slice::from_ref(&second), &[])?
    );
    Ok(())
}

#[test]
fn strict_main_cache_checks_outputs_before_reusing_historical_dependencies() -> eyre::Result<()> {
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let classes = plan.cache_dir.join("project/classes");
    let required = engine::required_main_class_output(&classes);
    let resources = plan.cache_dir.join("project/resources");
    let refmap = resources.join("sfm.refmap.json");
    let state = plan.cache_dir.join("project/main.inputs.sha1");
    fs::create_dir_all(required.parent().unwrap())?;
    fs::create_dir_all(&resources)?;
    fs::write(&required, b"compiled bytes")?;
    fs::write(&refmap, b"{}")?;
    let roots = [
        ("classes", classes.as_path()),
        ("resources", resources.as_path()),
    ];
    engine::project_compilation_cache::record(
        &plan.cache_dir,
        &state,
        "inputs",
        &roots,
        || Ok(()),
    )?;
    let mut context = ExecutionContext::new(&plan, CancellationToken::new())?;
    context.verify_compilation_outputs = true;
    context.compiler_image_identity = Some("synthetic-image-no-execution".to_owned());
    let allowed = engine::project_java_cache_reuse_allowed(&context)?;
    assert_eq!(
        engine::main_compilation_cache_matches(&context, &state, "inputs", &classes, &refmap)?,
        allowed
    );
    fs::write(&required, b"corrupt! bytes")?;
    assert!(!engine::main_compilation_cache_matches(
        &context, &state, "inputs", &classes, &refmap
    )?);
    context.compiler_image_identity = None;
    assert!(!engine::project_java_cache_reuse_allowed(&context)?);
    Ok(())
}

#[test]
fn project_java_collection_includes_parsers_from_identity_scoped_antlr_output() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan
        .minecraft_dir
        .join("build/sfm-toolchain/native-project")
        .join("5b2aed170c7de82c9d5614d915454edc9e0aa3fe5dc0ae89586fa9e08a1db80f");
    let generated = plan
        .cache_dir
        .join("project/generated-src/antlr/main/ca/teamdman/langs");
    let declared = plan.minecraft_dir.join("src/main/java/UsesParser.java");
    fs::create_dir_all(declared.parent().unwrap()).unwrap();
    fs::create_dir_all(&generated).unwrap();
    fs::write(&declared, "import ca.teamdman.langs.SFMLLexer;\n").unwrap();
    let parser = generated.join("SFMLLexer.java");
    fs::write(&parser, "package ca.teamdman.langs;\n").unwrap();
    fs::write(generated.join("SFML.tokens"), "tokens are not Java\n").unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    let sources = engine::collect_project_java_sources(&context, &generated).unwrap();
    assert!(sources.contains(&declared));
    assert!(sources.contains(&parser), "actual ANTLR output was omitted");
    assert_eq!(sources.len(), 2);
    let argfile = plan.cache_dir.join("project/javac-main.args");
    engine::write_javac_argfile(
        &context,
        &argfile,
        &[],
        &sources,
        &plan.cache_dir.join("project/classes"),
    )
    .unwrap();
    let arguments = fs::read_to_string(argfile).unwrap();
    let parser_argument = engine::escape_argfile_arg(parser.display().to_string());
    assert_eq!(
        arguments
            .lines()
            .filter(|line| *line == parser_argument)
            .count(),
        1,
        "the generated parser must reach javac exactly once",
    );
}

#[test]
fn project_java_collection_preserves_legacy_antlr_output() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let generated = plan
        .cache_dir
        .join("project/generated-src/antlr/main/ca/teamdman/langs");
    fs::create_dir_all(&generated).unwrap();
    let parser = generated.join("SFMLParser.java");
    fs::write(&parser, "package ca.teamdman.langs;\n").unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    assert_eq!(
        engine::collect_project_java_sources(&context, &generated).unwrap(),
        vec![parser],
    );
}

#[test]
fn legacy_source_exclusions_keep_existing_file_and_fingerprint_semantics() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    let exclusions = plan
        .minecraft_dir
        .join("gradle/source-excludes/1.19.2/datagen-java.txt");
    fs::create_dir_all(exclusions.parent().unwrap()).unwrap();
    fs::write(
        &exclusions,
        "# existing legacy configuration\nLegacy.java\n",
    )
    .unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    assert_eq!(
        engine::read_source_excludes(&context, "datagen").unwrap(),
        vec!["Legacy.java"],
    );
    assert_eq!(
        engine::source_exclusion_fingerprint_path(&context, "datagen").unwrap(),
        Some(exclusions),
    );
    assert_eq!(
        engine::read_source_excludes(&context, "gametest")
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        engine::source_exclusion_fingerprint_path(&context, "gametest").unwrap(),
        None,
    );
}

#[test]
fn project_java_collection_ignores_stale_legacy_parsers_and_preserves_declared_excludes() {
    let temporary = tempfile::tempdir().unwrap();
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("minecraft");
    plan.cache_dir = plan
        .minecraft_dir
        .join("build/sfm-toolchain/native-project/owned-identity");
    let generated = plan
        .cache_dir
        .join("project/generated-src/antlr/main/ca/teamdman/langs");
    let stale_root = plan
        .minecraft_dir
        .join("build/sfm-toolchain/project/generated-src/antlr/main/ca/teamdman/langs");
    let declared_root = plan.minecraft_dir.join("src/main/java");
    let excludes = plan
        .minecraft_dir
        .join("gradle/source-excludes/main-java.txt");
    for directory in [
        &generated,
        &stale_root,
        &declared_root,
        excludes.parent().unwrap(),
    ] {
        fs::create_dir_all(directory).unwrap();
    }
    let parser = generated.join("SFMLLexer.java");
    fs::write(&parser, "package ca.teamdman.langs;\n").unwrap();
    fs::write(stale_root.join("StaleParser.java"), "obsolete parser\n").unwrap();
    fs::write(declared_root.join("Excluded.java"), "excluded source\n").unwrap();
    fs::write(&excludes, "Excluded.java\nSFMLLexer.java\n").unwrap();
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    assert_eq!(
        engine::collect_project_java_sources(&context, &generated).unwrap(),
        vec![parser],
        "declared exclusions must not exclude generated parsers or import stale outputs",
    );
}

#[test]
#[ignore = "Requires explicit paths to an existing native project and its real ANTLR outputs; no JVM is launched"]
fn project_java_collection_replays_actual_native_antlr_outputs() {
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = PathBuf::from(
        env::var_os("SFM_TEST_NATIVE_MINECRAFT_ROOT").expect("explicit Minecraft root"),
    );
    let generated = PathBuf::from(
        env::var_os("SFM_TEST_NATIVE_GENERATED_ROOT").expect("explicit ANTLR output root"),
    );
    assert!(plan.minecraft_dir.is_absolute());
    assert!(generated.is_absolute());
    assert!(
        generated.starts_with(
            plan.minecraft_dir
                .join("build/sfm-toolchain/native-project")
        )
    );
    let context = ExecutionContext::new(&plan, CancellationToken::new()).unwrap();
    let parsers = engine::collect_java_sources_under(&context, &generated).unwrap();
    assert_eq!(parsers.len(), 12, "actual failing ANTLR output membership");
    for parser in &parsers {
        assert!(
            fs::read_to_string(parser)
                .unwrap()
                .contains("package ca.teamdman.langs;")
        );
    }
    let sources = engine::collect_project_java_sources(&context, &generated).unwrap();
    for parser in parsers {
        assert!(
            sources.contains(&parser),
            "missing real parser: {}",
            parser.display()
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_core_sdk_edit_prevents_project_output_recording() -> eyre::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    for core in ["bin/java", "bin/javac", "lib/modules", "release"] {
        for attack in ["contents", "replacement", "mode"] {
            let temp = tempfile::tempdir()?;
            let home = temp.path().join("sdk");
            for directory in ["bin", "conf", "lib"] {
                fs::create_dir_all(home.join(directory))?;
            }
            for name in ["bin/java", "bin/javac", "lib/modules", "release"] {
                fs::write(home.join(name), b"original SDK bytes")?;
                fs::set_permissions(home.join(name), fs::Permissions::from_mode(0o600))?;
            }
            let image = jar_build::local_dependency_image::LocalDependencyImage::capture_home(
                &home,
                "synthetic-core-identity",
                &CancellationToken::new(),
            )?;
            let mut plan = minimal_plan_for_paths();
            plan.cache_dir = temp.path().join("project-cache");
            let classes = plan.cache_dir.join("project/classes");
            fs::create_dir_all(&classes)?;
            fs::write(classes.join("Example.class"), b"synthetic compiler output")?;
            let state = plan.cache_dir.join("project/main.inputs.sha1");
            let mut context = engine::all_hit_compile_tests::context(&plan);
            context.compiler_image_identity = Some(image.identity().to_owned());
            context.compiler_image = Some(&image);
            engine::write_project_java_cache(
                &context,
                &state,
                "before-edit",
                &[("classes", &classes)],
            )?;
            let retained = (
                fs::read(&state)?,
                fs::read(state.with_extension("outputs.json"))?,
            );
            let path = home.join(core);
            match attack {
                "contents" => fs::write(&path, b"modified SDK bytes")?,
                "replacement" => {
                    fs::rename(&path, temp.path().join("retained-original"))?;
                    fs::write(&path, b"original SDK bytes")?;
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
                }
                _ => fs::set_permissions(&path, fs::Permissions::from_mode(0o400))?,
            }
            assert!(
                engine::write_project_java_cache(
                    &context,
                    &state,
                    "after-edit",
                    &[("classes", &classes)]
                )
                .is_err(),
                "{core}: {attack}"
            );
            let new_state = state.with_file_name("new.inputs.sha1");
            assert!(
                engine::write_project_java_cache(
                    &context,
                    &new_state,
                    "after-edit",
                    &[("classes", &classes)]
                )
                .is_err(),
                "{core}: {attack}"
            );
            assert!(!new_state.exists());
            assert!(!new_state.with_extension("outputs.json").exists());
            assert_eq!(fs::read(&state)?, retained.0);
            assert_eq!(fs::read(state.with_extension("outputs.json"))?, retained.1);
        }
    }
    Ok(())
}

// Exercises actual local javac and the production Linux image/fingerprint/output
// admission functions. This is not an NFRT or pinned-Minecraft qualification.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires SFM_LINUX_CACHE_TEST_JAVA_HOME selecting an already installed local SDK; never acquires one"]
fn linux_existing_javac_warm_output_admission() -> eyre::Result<()> {
    let home = PathBuf::from(
        std::env::var_os("SFM_LINUX_CACHE_TEST_JAVA_HOME")
            .ok_or_else(|| eyre::eyre!("local SDK not supplied"))?,
    );
    let temporary = tempfile::tempdir()?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = temporary.path().join("project");
    plan.cache_dir = plan.minecraft_dir.join("build/sfm-toolchain");
    let source = plan.minecraft_dir.join("SFM.java");
    let classes = plan.cache_dir.join("project/classes");
    let resources = plan.cache_dir.join("project/resources");
    let refmap = resources.join("sfm.refmap.json");
    let state = plan.cache_dir.join("project/main.inputs.sha1");
    fs::create_dir_all(&classes)?;
    fs::create_dir_all(&resources)?;
    fs::write(
        &source,
        b"package ca.teamdman.sfm; public class SFM { public static final int VALUE = 1; }",
    )?;
    fs::write(&refmap, b"{}")?;
    let mut core = Vec::new();
    for name in ["bin/java", "bin/javac", "release", "lib/modules"] {
        core.extend_from_slice(
            ContentHash::from_path(&home.join(name), ContentHashAlgorithm::Blake3)?
                .to_string()
                .as_bytes(),
        );
    }
    let cancel = CancellationToken::new();
    let image = jar_build::local_dependency_image::LocalDependencyImage::capture_home(
        &home,
        &crate::source_projection::provenance::sha256(&core),
        &cancel,
    )?;
    let mut context = ExecutionContext::new(&plan, cancel)?;
    context.verify_compilation_outputs = true;
    context.compiler_image_identity = Some(image.identity().to_owned());
    context.compiler_image = Some(&image);
    let mut child = std::process::Command::new(home.join("bin/javac"))
        .arg("-proc:none")
        .arg("-d")
        .arg(&classes)
        .arg(&source)
        .spawn()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait()? {
            eyre::ensure!(status.success(), "local javac failed");
            break;
        }
        if std::time::Instant::now() > deadline {
            child.kill()?;
            child.wait()?;
            eyre::bail!("bounded local javac test timed out");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let fingerprint =
        engine::input_fingerprint(&context, "javac-main", std::slice::from_ref(&source), &[])?;
    engine::write_project_java_cache(
        &context,
        &state,
        &fingerprint,
        &[("classes", &classes), ("resources", &resources)],
    )?;
    let output = engine::required_main_class_output(&classes);
    let before = (fs::metadata(&output)?.modified()?, fs::read(&output)?);
    assert!(engine::main_compilation_cache_matches(
        &context,
        &state,
        &fingerprint,
        &classes,
        &refmap
    )?);
    assert_eq!(fs::metadata(&output)?.modified()?, before.0);
    assert_eq!(fs::read(&output)?, before.1);
    fs::write(
        &source,
        b"package ca.teamdman.sfm; public class SFM { public static final int VALUE = 2; }",
    )?;
    let changed =
        engine::input_fingerprint(&context, "javac-main", std::slice::from_ref(&source), &[])?;
    assert_ne!(fingerprint, changed);
    assert!(!engine::main_compilation_cache_matches(
        &context, &state, &changed, &classes, &refmap
    )?);
    Ok(())
}
