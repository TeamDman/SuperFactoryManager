use super::Resolver;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::MavenCoordinate;

#[test]
fn unknown_catalog_artifacts_are_refused_before_cache_or_network() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let cache = temp.path().join("must-not-create");
    let lock = ArtifactLockfile {
        neoform: None,
        schema_version: 1,
        minecraft_version: "1.19.2".to_owned(),
        maven_cache_dir: cache.clone(),
        allow_local_artifact_cache: false,
        repositories: Vec::new(),
        dependencies: Vec::new(),
        artifacts: Vec::new(),
    };
    let resolver = Resolver::new(
        cache.clone(),
        Vec::new(),
        false,
        false,
        Vec::new(),
        Some(lock),
        None,
        CancellationToken::new(),
    )?
    .require_immutable_catalog()?;
    let coordinate = MavenCoordinate::parse("invalid.example:absent:1")?;
    let error = resolver
        .resolve_artifact(
            ArtifactId::from("proof"),
            &coordinate,
            ArtifactPurpose::from("refusal proof"),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("absent from the captured profile lock"),
        "{error}"
    );
    assert!(!cache.exists());
    drop(
        Resolver::new(
            cache,
            Vec::new(),
            false,
            false,
            Vec::new(),
            None,
            None,
            CancellationToken::new(),
        )?
        .require_immutable_catalog()
        .unwrap_err(),
    );
    Ok(())
}
