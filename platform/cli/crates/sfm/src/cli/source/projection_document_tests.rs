use crate::cli::InvocationHomes;
use crate::cli::source::SourceArgs;
use crate::cli::source::SourceCommand;
use crate::cli::source::SourceProjectionArgs;
use crate::cli::source::SourceProjectionCheckArgs;
use crate::cli::source::SourceProjectionCommand;
use crate::cli::source::SourceRenderArgs;
use eyre::Result;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::core_catalog::fixture_catalog_json;
use sfm_projection::core_catalog::write_project_catalog_fixture;
use sfm_projection::oracle_bindings::OracleBindings;
use sfm_projection::oracle_bindings::ProjectionOracle;
use sfm_projection::projection_definitions::CATALOG_PATH;
use sfm_projection::projections_document::ProjectionCatalogV1;
use sfm_projection::projections_document::pinned_catalog_context_identity;
use sfm_projection::sfm_repo_path::SfmRepoPath;
use std::fs;
use tempfile::tempdir;

const PROJECTION: &str = "custom/mc-1.19.2";

#[test]
fn invalid_versioned_catalogs_do_not_fall_back_to_historical_metadata() {
    for json in [
        r#"{"schema_version":2}"#,
        r#"{"schema_version":null}"#,
        r#"{"schema_version":"1"}"#,
        r#"{"schema_version":1,"projections":{},"features":{}}"#,
        r#"{"schema_version":1,"features":{},"features":{},"projections":{}}"#,
    ] {
        drop(
            pinned_catalog_context_identity(
                json,
                PROJECTION,
                || panic!("versioned catalog requested historical features"),
                || panic!("versioned catalog requested historical mod version"),
            )
            .unwrap_err(),
        );
    }
}

#[test]
fn editing_an_oracle_preserves_the_generation_context() -> Result<()> {
    let fixture = tempdir()?;
    let _ = write_project_catalog_fixture(fixture.path(), PROJECTION, "1.19.2")?;
    let file = fixture.path().join(CATALOG_PATH);
    let before = CoreCatalog::load(fixture.path(), fixture.path())?;
    let identity = before.catalog.context_identity(PROJECTION)?;
    let mut changed = before;
    changed.catalog.0.get_mut(PROJECTION).unwrap().oracle = Some(ProjectionOracle {
        reference: "refs/tags/fixture".into(),
        commit: "a".repeat(40),
        tree: "b".repeat(40),
        source_prefix: "platform/minecraft".into(),
        expected_files: 1,
        inventory_identity: format!("sha256:{}", "c".repeat(64)),
    });
    fs::write(file, changed.to_document_json()?)?;
    let after = CoreCatalog::load(fixture.path(), fixture.path())?;
    assert_eq!(identity, after.catalog.context_identity(PROJECTION)?);
    let bindings = OracleBindings::from_catalog(&after)?;
    assert_eq!(bindings.bindings.len(), 1);
    assert_eq!(bindings.bindings[0].projection, PROJECTION);
    Ok(())
}

#[test]
fn unified_catalog_rejects_duplicate_nested_map_keys() {
    let definition = r#"{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":[]}"#;
    let rows = format!(r#"{{"{PROJECTION}":{definition},"{PROJECTION}":{definition}}}"#);
    assert!(ProjectionCatalogV1::parse(&fixture_catalog_json(&rows, "{}")).is_err());
    let row = format!(r#"{{"{PROJECTION}":{definition}}}"#);
    let duplicate_features = r#"{"x":{"supported_targets":["1.19.2"],"requires":[]},"\u0078":{"supported_targets":["1.19.2"],"requires":[]}}"#;
    assert!(ProjectionCatalogV1::parse(&fixture_catalog_json(&row, duplicate_features)).is_err());
}

#[test]
fn feature_span_is_exact_and_valid_catalogs_reject_trailing_input() -> Result<()> {
    let features = r#"{ "feature": { "supported_targets": ["1.19.2"], "requires": [] } }"#;
    let row = r#"{"a":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":[]}}"#;
    let json = fixture_catalog_json(row, features);
    let (_, span) = ProjectionCatalogV1::parse(&json)?;
    assert_eq!(&json[span], features);
    for suffix in ["{}", "garbage", ","] {
        let input = format!("{json}{suffix}");
        let error = ProjectionCatalogV1::parse(&input)
            .err()
            .expect("trailing bytes");
        assert!(format!("{error:#}").contains("trailing bytes"));
    }
    Ok(())
}

#[test]
fn reverse_lookup_resolves_only_an_exact_project_root() -> Result<()> {
    let fixture = tempdir()?;
    let project = write_project_catalog_fixture(fixture.path(), PROJECTION, "1.21")?;
    let expected_repo = SfmRepoPath::try_from(fixture.path())?;
    let (repo, key) = SfmRepoPath::for_projection(&project)?;
    assert_eq!(repo, expected_repo);
    assert_eq!(key, PROJECTION);
    let child = project.join("src");
    fs::create_dir(&child)?;
    drop(SfmRepoPath::for_projection(&child).unwrap_err());
    Ok(())
}

#[test]
fn render_and_check_reject_invalid_enabled_features() -> Result<()> {
    let fixture = tempdir()?;
    let repo = fixture.path();
    let projections_path = repo.join(CATALOG_PATH);
    fs::create_dir_all(projections_path.parent().unwrap())?;
    let features = r#"{
            "base": {"supported_targets": ["1.19.2"], "requires": []},
            "dependent": {"supported_targets": ["1.19.2"], "requires": ["base"]},
            "other_target": {"supported_targets": ["1.21.0"], "requires": []}
        }"#;
    let homes = InvocationHomes::new(
        AppHome(repo.join("unused-application-home")),
        Err(eyre::eyre!("projection render and check need no cache")),
    );
    for (enabled, diagnostic) in [
        ("unknown", "unknown enabled feature `unknown`"),
        (
            "other_target",
            "enabled feature `other_target` does not support target `1.19.2`",
        ),
        (
            "dependent",
            "enabled feature `dependent` requires enabled feature `base`",
        ),
    ] {
        fs::write(
            &projections_path,
            fixture_catalog_json(
                &format!(
                    r#"{{"{PROJECTION}": {{"minecraft_version": "1.19.2", "mod_version":"4.34.0","environment": "dev", "features": ["{enabled}"]}}}}"#
                ),
                features,
            ),
        )?;
        for command in [
            SourceCommand::Render(SourceRenderArgs {
                repo_root: Some(repo.to_path_buf()),
                projection: PROJECTION.to_owned(),
                file: "src/main/java/Example.java".to_owned(),
            }),
            SourceCommand::Projection(SourceProjectionArgs {
                command: SourceProjectionCommand::Check(SourceProjectionCheckArgs {
                    repo_root: Some(repo.to_path_buf()),
                    projection: PROJECTION.to_owned(),
                }),
            }),
        ] {
            let error = SourceArgs { command }
                .invoke_in(&CancellationToken::new(), repo, &homes)
                .unwrap_err();
            assert!(format!("{error:#}").contains(diagnostic), "{error:#}");
        }
    }
    Ok(())
}
