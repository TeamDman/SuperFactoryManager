use super::Resolver;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::SourceBuildSystem;
use crate::jar_build::engine::read_artifact_provenance;
use crate::jar_build::source_build_receipt;
use crate::jar_build::source_build_receipt::RECEIPT_KEY;
use crate::jar_build::source_build_receipt::test_fixtures::resolver_fixture;
use crate::toolchain_lockfile_schema;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[test]
fn source_build_remote_spelling_reuses_the_managed_repository() -> eyre::Result<()> {
    let (root, _path, entry) = resolver_fixture();
    let resolved = resolver(root.path(), entry, false, false)?;
    let commit = "f33ff1f438caa55d58ef1f0a08091997353afcb8";
    let locked_root = Path::new("$sfm-cache/source-builds/fixture");
    let plain = resolved.source_build_checkout_paths(
        "https://github.com/mekanism/Mekanism",
        commit,
        locked_root,
        &SourceBuildSystem::GradleWrapper,
    )?;
    let trailing_slash = resolved.source_build_checkout_paths(
        "https://github.com/mekanism/Mekanism/",
        commit,
        locked_root,
        &SourceBuildSystem::GradleWrapper,
    )?;
    assert_eq!(plain, trailing_slash);
    Ok(())
}

fn resolver(
    root: &Path,
    entry: ArtifactLockEntry,
    refresh: bool,
    materialization_only: bool,
) -> eyre::Result<Resolver> {
    let lock = ArtifactLockfile {
        neoform: None,
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "26.1.2".into(),
        maven_cache_dir: "$sfm-cache/maven".into(),
        allow_local_artifact_cache: false,
        repositories: Vec::new(),
        dependencies: Vec::new(),
        artifacts: vec![entry],
    };
    Resolver::new(
        root.join("maven"),
        Vec::new(),
        refresh,
        false,
        Vec::new(),
        (!materialization_only).then(|| lock.clone()),
        materialization_only.then_some(lock),
        CancellationToken::new(),
    )
}

#[test]
fn producer_native_uses_isolated_locked_output_without_overwriting_old_maven_bytes()
-> eyre::Result<()> {
    let (root, path, entry) = resolver_fixture();
    let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
    let resolved = resolver(root.path(), entry, false, false)?;
    let old = resolved.cache_path_for(&coordinate);
    fs::create_dir_all(old.parent().unwrap())?;
    fs::write(&old, b"historical Maven bytes")?;
    let artifact = resolved.resolve_artifact(
        ArtifactId::from("receipt"),
        &coordinate,
        ArtifactPurpose::from("native receipt test"),
    )?;
    assert_eq!(artifact.cache_path, path);
    assert_eq!(fs::read(old)?, b"historical Maven bytes");
    assert!(read_artifact_provenance(&path)?.is_some());
    Ok(())
}

#[test]
fn missing_producer_output_checks_recipe_then_refuses_before_effects() -> eyre::Result<()> {
    for absent_parent in [false, true] {
        let (root, path, entry) = resolver_fixture();
        fs::remove_file(&path)?;
        if absent_parent {
            fs::remove_dir(path.parent().expect("fixture output parent"))?;
        }
        let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
        let resolved = resolver(root.path(), entry, false, false)?;
        assert_eq!(
            resolved.producer_cache_path(&coordinate)?,
            Some(path.clone())
        );
        let error = resolved
            .resolve_artifact(
                ArtifactId::from("missing-producer"),
                &coordinate,
                ArtifactPurpose::from("missing producer refusal"),
            )
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("external input closure is not sealed"),
            "{error}"
        );
        assert!(!path.exists());
        assert!(!root.path().join("maven").exists());
        assert!(!root.path().join("source-builds-gix").exists());
    }
    Ok(())
}

#[test]
fn producer_native_missing_or_invalid_proof_refuses_before_cache_sidecar_and_network()
-> eyre::Result<()> {
    for case in 0..8 {
        let (root, path, mut entry) = resolver_fixture();
        let pin = entry.source_build.as_ref().unwrap().environment[RECEIPT_KEY].clone();
        let receipt = root.path().join(format!("producer-receipts/{pin}.json"));
        match case {
            0 => {
                entry
                    .source_build
                    .as_mut()
                    .unwrap()
                    .environment
                    .remove(RECEIPT_KEY);
            }
            1 => fs::remove_file(&receipt)?,
            2 => fs::write(&receipt, b"{}")?,
            3 => entry.source_git.as_mut().unwrap().commit = "c".repeat(40),
            4 => {
                entry.source_git.as_mut().unwrap().remote_url =
                    Some("https://example.invalid/other".into());
            }
            5 => fs::write(&path, b"tampered output")?,
            6 => {
                entry.source_build.as_mut().unwrap().build_system = SourceBuildSystem::CargoCommand;
            }
            _ => entry.cache_path = "$sfm-cache/../outside.jar".into(),
        }
        let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
        let resolved = resolver(root.path(), entry, false, case == 4)?;
        assert!(
            resolved
                .resolve_artifact(
                    ArtifactId::from("refusal"),
                    &coordinate,
                    ArtifactPurpose::from("refusal")
                )
                .is_err(),
            "case {case}"
        );
        assert!(
            !root.path().join("maven").exists(),
            "refusal created Maven cache case {case}"
        );
        assert!(
            read_artifact_provenance(&path)?.is_none(),
            "refusal wrote provenance case {case}"
        );
        assert!(
            !root.path().join("source-builds-gix").exists(),
            "refusal created checkout case {case}"
        );
    }
    Ok(())
}

#[test]
fn producer_native_direct_cache_plan_and_refresh_cannot_bypass_proof() -> eyre::Result<()> {
    let (root, path, mut entry) = resolver_fixture();
    let coordinate = MavenCoordinate::parse(entry.coordinate.as_deref().unwrap())?;
    let hash = entry.hash;
    entry
        .source_build
        .as_mut()
        .unwrap()
        .environment
        .remove(RECEIPT_KEY);
    let resolved = resolver(root.path(), entry, false, false)?;
    drop(
        resolved
            .cached_artifact_plan(
                &ArtifactId::from("direct"),
                &coordinate,
                path.clone(),
                &ArtifactPurpose::from("direct"),
                hash,
            )
            .unwrap_err(),
    );
    assert!(read_artifact_provenance(&path)?.is_none());
    let (root, path, entry) = resolver_fixture();
    let resolved = resolver(root.path(), entry, true, false)?;
    drop(
        resolved
            .resolve_artifact(
                ArtifactId::from("refresh"),
                &coordinate,
                ArtifactPurpose::from("refresh"),
            )
            .unwrap_err(),
    );
    assert!(read_artifact_provenance(&path)?.is_none());
    Ok(())
}

#[test]
#[ignore = "requires the retained local fresh producer outputs; run explicitly with SFM_PRODUCER_REAL_FIXTURE"]
fn producer_native_real_completed_main_and_api_receipts() -> eyre::Result<()> {
    let root = PathBuf::from(env::var("SFM_PRODUCER_REAL_FIXTURE")?);
    let raw = fs::read_to_string(root.join("canonical-lock.json"))?;
    let current = toolchain_lockfile_schema::read_current(&raw)?;
    let lock = super::super::project_current_lockfile_for_audit(current, "26.1.2");
    let resolved = Resolver::new(
        root.join("minecraft-toolchain/maven"),
        Vec::new(),
        false,
        false,
        Vec::new(),
        Some(lock),
        None,
        CancellationToken::new(),
    )?;
    for notation in [
        "mekanism:Mekanism:26.1.2-10.8.0.86",
        "mekanism:Mekanism:26.1.2-10.8.0.86:api",
    ] {
        let coordinate = MavenCoordinate::parse(notation)?;
        let plan = resolved.resolve_artifact(
            ArtifactId::from("real-producer"),
            &coordinate,
            ArtifactPurpose::from("real completed producer"),
        )?;
        assert!(
            plan.cache_path
                .to_string_lossy()
                .contains("producer-outputs")
        );
        assert!(
            source_build_receipt::verify(
                root.join("minecraft-toolchain").as_path(),
                &plan.cache_path,
                Some(notation),
                plan.content_hash.unwrap(),
                plan.provenance.source_git.as_ref(),
                plan.provenance.source_build.as_ref()
            )?
            .is_some()
        );
    }
    Ok(())
}
