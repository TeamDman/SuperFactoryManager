use crate::cli::Cli;
use crate::cli::InvocationHomes;
use crate::cli::output::OutputFormat;
use eyre::Result;
use sfm_build::curseforge::CurseforgeGameVersion;
use sfm_build::curseforge::CurseforgeGameVersionId;
use sfm_build::curseforge::CurseforgeGameVersionTypeId;
use sfm_build::source_projection::catalog_release::CatalogReleaseCompatibility;
use sfm_build::source_projection::catalog_release::catalog_release_artifact_fixture::write_fixture_artifact;
use sfm_build::source_projection::catalog_release::catalog_release_fixture::CatalogReleaseFixture;
use sfm_build::source_projection::catalog_release::catalog_release_fixture::inventory;
use sfm_core::cancellation::CancellationToken;
use sfm_core::git_fixture;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::fs;
fn provider_bytes(fixture: &CatalogReleaseFixture) -> Result<Vec<u8>> {
    let metadata = fixture.prepare()?;
    let compatibility = CatalogReleaseCompatibility::for_metadata(&metadata)?;
    let rows = compatibility
        .curseforge_names
        .iter()
        .enumerate()
        .map(|(slot, name)| {
            let kind = match name.as_str() {
                "Client" | "Server" => 75_208,
                "Forge" | "NeoForge" => 68_441,
                name if name.starts_with("Java ") => 2,
                _ => 777,
            };
            CurseforgeGameVersion {
                id: CurseforgeGameVersionId(u64::try_from(slot).unwrap() + 100),
                game_version_type_id: Some(CurseforgeGameVersionTypeId(kind)),
                name: name.clone(),
                slug: None,
            }
        })
        .collect::<Vec<_>>();
    Ok(facet_json::to_string(&rows)?.into_bytes())
}

#[test]
fn cli_prepare_reaches_verified_payload_operation_with_explicit_inputs() -> Result<()> {
    let fixture = CatalogReleaseFixture::new("1.19.2")?;
    fixture.publish();
    git_fixture::commit(fixture.repository(), "Fixture");
    let jar = "build/libs/review.jar".to_owned();
    write_fixture_artifact(&fixture, &jar)?;
    fs::write(
        fixture.repository().join("offline-versions.json"),
        provider_bytes(&fixture)?,
    )?;
    let temporary = tempfile::tempdir()?;
    let homes = InvocationHomes::new(
        AppHome(temporary.path().join("app")),
        Ok(CacheHome(temporary.path().join("cache"))),
    );
    let cli = figue::from_slice::<Cli>(&[
        "source",
        "release",
        "prepare",
        "--repo-root",
        ".",
        "--projection",
        &fixture.key,
        "--expected-mod-version",
        "4.35.0",
        "--jar",
        &jar,
        "--curseforge-game-versions",
        "offline-versions.json",
    ])
    .into_result()?
    .get_silent();
    let before = inventory(fixture.repository())?;
    let output = cli.invoke_in(CancellationToken::new(), fixture.repository(), &homes)?;
    let json = output.render(Some(OutputFormat::Json), false)?.unwrap();
    assert!(json.contains("sfm:catalog_release_preparation@1"));
    assert_eq!(before, inventory(fixture.repository())?);
    Ok(())
}
