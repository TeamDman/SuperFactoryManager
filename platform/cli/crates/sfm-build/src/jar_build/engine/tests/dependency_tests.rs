use crate::jar_build::engine;
use crate::jar_build::engine::DependencyPlan;
use crate::jar_build::engine::DependencySource;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::LoaderToolchainPlan;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::RunKind;
use crate::jar_build::engine::compare_version_text;
use crate::jar_build::engine::dependency_selected_for_run;
use crate::jar_build::engine::is_api_classifier;
use crate::jar_build::engine::parchment_coordinate;
use crate::jar_build::engine::parse_maven_versions;
use crate::jar_build::engine::resolve_loader_toolchain;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use crate::toolchain_lockfile_schema::version::v3::DataRunPolicyV3;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;

#[test]
fn legacy_dependency_remap_rejects_truncated_and_corrupt_cached_jars() -> eyre::Result<()> {
    let dir = tempfile::tempdir()?;
    let good = dir.path().join("good.jar");
    let mut writer = zip::ZipWriter::new(fs::File::create(&good)?);
    writer.start_file(
        "payload.bin",
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    Write::write_all(&mut writer, b"known-payload")?;
    writer.finish()?;
    engine::verify_complete_dependency_jar(&good)?;

    let valid_bytes = fs::read(&good)?;
    let truncated = dir.path().join("truncated.jar");
    fs::write(&truncated, &valid_bytes[..20])?;
    assert!(engine::verify_complete_dependency_jar(&truncated).is_err());
    assert_eq!(fs::read(&truncated)?, valid_bytes[..20]);

    let mut corrupt_bytes = valid_bytes.clone();
    let payload = b"known-payload";
    let offset = corrupt_bytes
        .windows(payload.len())
        .position(|window| window == payload)
        .ok_or_else(|| eyre::eyre!("test ZIP payload not found"))?;
    corrupt_bytes[offset] ^= 1;
    let corrupt = dir.path().join("corrupt.jar");
    fs::write(&corrupt, &corrupt_bytes)?;
    assert!(engine::verify_complete_dependency_jar(&corrupt).is_err());
    assert_eq!(fs::read(&corrupt)?, corrupt_bytes);
    Ok(())
}

#[test]
fn legacy_dependency_remap_publishes_only_complete_successful_outputs() -> eyre::Result<()> {
    use crate::cancellation::CancellationToken;
    use engine::PendingDependencyJar;
    use std::io::Write as _;

    let dir = tempfile::tempdir()?;
    let destination = dir.path().join("remapped.jar");
    let token = CancellationToken::new();
    let partial = |pending: &PendingDependencyJar<'_>| -> eyre::Result<()> {
        fs::write(pending.path(), b"PK partial")?;
        assert!(!destination.exists());
        Ok(())
    };
    let failed = PendingDependencyJar::produce(&destination, &token, |pending| {
        partial(pending)?;
        eyre::bail!("child failed after writing");
    });
    assert!(failed.is_err());
    assert!(PendingDependencyJar::produce(&destination, &token, partial).is_err());
    assert_eq!(fs::read_dir(dir.path())?.count(), 0);

    let write_valid = |pending: &PendingDependencyJar<'_>| -> eyre::Result<()> {
        let mut zip = zip::ZipWriter::new(fs::File::create(pending.path())?);
        zip.start_file("example.class", SimpleFileOptions::default())?;
        zip.write_all(b"example")?;
        zip.finish()?;
        Ok(())
    };
    let cancelled = CancellationToken::new();
    assert!(
        PendingDependencyJar::produce(&destination, &cancelled, |pending| {
            write_valid(pending)?;
            cancelled.request_cancel("after producer write");
            Ok(())
        })
        .is_err()
    );
    assert!(!destination.exists());

    PendingDependencyJar::produce(&destination, &token, write_valid)?;
    engine::verify_complete_dependency_jar(&destination)?;
    let collision = dir.path().join("other.jar");
    assert!(
        PendingDependencyJar::produce(&collision, &token, |pending| {
            write_valid(pending)?;
            fs::write(&collision, b"existing invalid evidence")?;
            Ok(())
        })
        .is_err()
    );
    assert_eq!(fs::read(collision)?, b"existing invalid evidence");
    assert_eq!(fs::read_dir(dir.path())?.count(), 2);
    Ok(())
}

#[test]
fn parses_classifier_coordinate() {
    let coordinate = MavenCoordinate::parse("net.minecraftforge:forge:1.19.2-43.4.0:userdev")
        .expect("coordinate should parse");
    assert_eq!(
        coordinate.to_string(),
        "net.minecraftforge:forge:1.19.2-43.4.0:userdev"
    );
    assert_eq!(coordinate.file_name(), "forge-1.19.2-43.4.0-userdev.jar");
}

#[test]
fn parses_zip_coordinate() {
    let coordinate =
        MavenCoordinate::parse("de.oceanlabs.mcp:mcp_config:1.19.2-20220805.130853@zip")
            .expect("coordinate should parse");
    assert_eq!(
        coordinate.file_name(),
        "mcp_config-1.19.2-20220805.130853.zip"
    );
}

#[test]
fn parses_parchment_date_first_and_mc_first_versions() {
    assert_eq!(
        parchment_coordinate("2022.11.27-1.19.2")
            .expect("date-first parchment coordinate should parse")
            .to_string(),
        "org.parchmentmc.data:parchment-1.19.2:2022.11.27@zip"
    );
    assert_eq!(
        parchment_coordinate("1.19.3-2023.03.12-1.19.4")
            .expect("mc-first parchment coordinate should parse")
            .to_string(),
        "org.parchmentmc.data:parchment-1.19.3:2023.03.12@zip"
    );
}

#[test]
fn project_tools_include_default_antlr_classpath_without_a_declared_codegen_dependency() {
    let mut coordinates = Vec::new();

    engine::add_project_tool_coordinates(&mut coordinates, &[])
        .expect("default ANTLR toolchain should be supported");

    assert_eq!(coordinates.len(), 8);
    assert!(coordinates.iter().any(|(id, coordinate, _)| {
        id.0 == "antlr-tool" && coordinate.to_string() == "org.antlr:antlr4:4.9.1"
    }));
}

#[test]
fn detects_loader_toolchain_from_versioned_dependencies() {
    let forge = vec![engine::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.minecraftforge:forge:1.19.2-43.4.0")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
    }];
    let forge_plan = resolve_loader_toolchain(&forge, "1.19.2", "43.4.0")
        .expect("forge toolchain should resolve");
    assert_eq!(forge_plan.kind, LoaderToolchainKind::ForgeGradleForge);
    assert_eq!(
        forge_plan.userdev_coordinate,
        "net.minecraftforge:forge:1.19.2-43.4.0:userdev"
    );

    let transitional_neoforge = vec![engine::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.neoforged:forge:1.20.1-47.1.65")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
    }];
    let transitional_plan = resolve_loader_toolchain(&transitional_neoforge, "1.20.1", "47.1.65")
        .expect("transitional neoforge toolchain should resolve");
    assert_eq!(
        transitional_plan.kind,
        LoaderToolchainKind::ForgeGradleNeoForgeGroup
    );
    assert_eq!(
        transitional_plan.userdev_coordinate,
        "net.neoforged:forge:1.20.1-47.1.65:userdev"
    );

    let neogradle = vec![engine::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.neoforged:neoforge:20.2.86")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
    }];
    let neogradle_plan = resolve_loader_toolchain(&neogradle, "1.20.2", "20.2.86")
        .expect("neogradle toolchain should resolve");
    assert_eq!(neogradle_plan.kind, LoaderToolchainKind::NeoGradleUserdev);
    assert_eq!(
        neogradle_plan.userdev_coordinate,
        "net.neoforged:neoforge:20.2.86:userdev"
    );
}

#[test]
fn forge_project_dependency_planning_includes_plain_compile_inputs() {
    let forge_toolchain = LoaderToolchainPlan {
        kind: LoaderToolchainKind::ForgeGradleForge,
        base_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0".to_string(),
        userdev_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_string(),
        sources_coordinate: Some("net.minecraftforge:forge:1.19.2-43.4.0:sources".to_string()),
        universal_coordinate: Some("net.minecraftforge:forge:1.19.2-43.4.0:universal".to_string()),
    };

    let mekanism_api = engine::ParsedDependency {
        configuration: "implementation".to_string(),
        coordinate: MavenCoordinate::parse("mekanism:Mekanism:1.19.2-10.3.8.477:api")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
    };
    assert!(engine::should_plan_project_dependency(
        &forge_toolchain,
        &mekanism_api
    ));

    let minecraft_base = engine::ParsedDependency {
        configuration: "minecraft".to_string(),
        coordinate: MavenCoordinate::parse("net.minecraftforge:forge:1.19.2-43.4.0")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
    };
    assert!(!engine::should_plan_project_dependency(
        &forge_toolchain,
        &minecraft_base
    ));

    let test_only = engine::ParsedDependency {
        configuration: "testImplementation".to_string(),
        coordinate: MavenCoordinate::parse("org.junit.jupiter:junit-jupiter-api:5.10.0")
            .expect("coordinate should parse"),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
    };
    assert!(!engine::should_plan_project_dependency(
        &forge_toolchain,
        &test_only
    ));
}

#[test]
fn forge_deobfuscation_only_transforms_loader_managed_mods() {
    let mut dependency = DependencyPlan {
        configuration: "implementation".to_owned(),
        bundle: None,
        artifact_treatment: ArtifactTreatmentV3::Plain,
        data_run_policy: DataRunPolicyV3::Exclude,
        notation: "example:api:1".to_owned(),
        resolved_notation: "example:api:1".to_owned(),
        source: DependencySource::Maven,
        cache_path: PathBuf::from("api.jar"),
        url: None,
        dynamic_version: false,
    };
    assert!(!engine::requires_forge_dependency_deobf(&dependency));
    dependency.artifact_treatment = ArtifactTreatmentV3::LoaderManagedMod;
    assert!(engine::requires_forge_dependency_deobf(&dependency));
}

#[test]
fn v3_dependency_projection_preserves_semantic_treatment_and_scope() {
    let lockfile = toolchain_lockfile_schema::read_current(include_str!(
        "../../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
    ))
    .expect("v3 fixture");
    let projected = engine::project_v3_dependencies(&lockfile).expect("v3 projection");

    let cc: Vec<_> = projected
        .iter()
        .filter(|dependency| {
            dependency.coordinate.to_string() == "org.squiddev:cc-tweaked-1.19.2:1.101.3"
        })
        .collect();
    assert_eq!(cc.len(), 2);
    assert!(cc.iter().all(|dependency| dependency.loader_managed()));
    assert!(
        cc.iter()
            .all(|dependency| { dependency.data_run_policy == DataRunPolicyV3::Include })
    );
    assert_eq!(
        cc.iter()
            .map(|dependency| dependency.configuration.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["gametestImplementation", "implementation"])
    );

    let mekanism_api = projected
        .iter()
        .find(|dependency| {
            dependency.coordinate.to_string() == "mekanism:Mekanism:1.19.2-10.3.8.477:api"
        })
        .expect("Mekanism API projection");
    assert_eq!(mekanism_api.configuration, "implementation");
    assert!(!mekanism_api.loader_managed());
    let vox_java = projected
        .iter()
        .find(|dependency| {
            dependency.coordinate.to_string() == "org.facet:teamy-vox-java:0.10.0-rc.7"
        })
        .expect("Vox Java projection");
    assert_eq!(vox_java.configuration, "implementation");
    assert!(!vox_java.loader_managed());
    assert_eq!(vox_java.data_run_policy, DataRunPolicyV3::Include);
    let solo_smoke_plain: Vec<_> = projected
        .iter()
        .filter(|dependency| {
            !dependency.loader_managed()
                && dependency_selected_for_run(
                    &dependency.configuration,
                    dependency.data_run_policy,
                    RunKind::ClientSmoke,
                )
                && !is_api_classifier(&dependency.coordinate)
        })
        .map(|dependency| dependency.coordinate.to_string())
        .collect();
    assert!(
        solo_smoke_plain
            .iter()
            .any(|coordinate| { coordinate == "org.facet:teamy-vox-java:0.10.0-rc.7" })
    );
    assert!(
        !solo_smoke_plain
            .iter()
            .any(|coordinate| coordinate.starts_with("mekanism:Mekanism:"))
    );
    assert!(projected.iter().any(|dependency| {
        dependency.configuration == "minecraft"
            && dependency.coordinate.to_string() == "net.minecraftforge:forge:1.19.2-43.4.0"
    }));
    assert!(projected.iter().any(|dependency| {
        dependency.configuration == "antlr"
            && dependency.coordinate.to_string() == "org.antlr:antlr4:4.9.1"
    }));
    assert!(!projected.iter().any(|dependency| {
        dependency.coordinate.to_string() == "org.vineflower:vineflower:1.12.0"
    }));
}

#[test]
fn parses_maven_metadata_versions() {
    let versions = parse_maven_versions(
        "<metadata><versioning><versions><version>1.0.0</version><version>1.0.1</version></versions></versioning></metadata>",
    );
    assert_eq!(versions, vec!["1.0.0", "1.0.1"]);
}

#[test]
fn compares_numeric_version_segments() {
    assert_eq!(compare_version_text("1.2.10", "1.2.9"), Ordering::Greater);
}
