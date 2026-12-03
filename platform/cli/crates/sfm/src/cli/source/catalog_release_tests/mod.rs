use crate::cli::Cli;
use crate::cli::InvocationHomes;
use crate::cli::output::OutputFormat;
use eyre::Result;
use sfm_build::source_projection::catalog_release::catalog_release_fixture::CatalogReleaseFixture;
use sfm_build::source_projection::catalog_release::catalog_release_fixture::inventory;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::path::Path;
mod preparation;

fn assert_json_string(json: &str, key: &str, value: &str) {
    let expected = format!("\"{key}\": {}", facet_json::to_string(value).unwrap());
    assert!(json.contains(&expected), "missing {expected} in {json}");
}

fn invoke_cli(
    fixture: &CatalogReleaseFixture,
    invocation_dir: &Path,
    root: Option<&str>,
) -> Result<String> {
    let mut args = vec![
        "source",
        "release",
        "plan",
        "--projection",
        fixture.key.as_str(),
        "--expected-mod-version",
        "4.35.0",
    ];
    if let Some(root) = root {
        args.extend(["--repo-root", root]);
    }
    let cli = figue::from_slice::<Cli>(&args).into_result()?.get_silent();
    let temporary = tempfile::tempdir()?;
    let homes = InvocationHomes::new(
        AppHome(temporary.path().join("settings")),
        Ok(CacheHome(temporary.path().join("cache"))),
    );
    let output = cli.invoke_in(CancellationToken::new(), invocation_dir, &homes)?;
    assert_eq!(output.exit_code(), 0);
    output
        .render(Some(OutputFormat::Json), false)?
        .ok_or_else(|| eyre::eyre!("missing release plan output"))
}

#[test]
fn cli_dispatch_discovers_project_checkout_and_resolves_explicit_relative_root() -> Result<()> {
    let fixture = CatalogReleaseFixture::new("1.21.0")?;
    fixture.publish();
    let before = inventory(fixture.repository())?;
    let discovered = invoke_cli(&fixture, &fixture.root(), None)?;
    let invocation_dir = fixture.repository().parent().unwrap();
    let relative_root = fixture.repository().file_name().unwrap().to_str().unwrap();
    let explicit = invoke_cli(&fixture, invocation_dir, Some(relative_root))?;
    assert_eq!(discovered, explicit);
    assert_json_string(&discovered, "target_id", "1.21.0");
    assert_json_string(&discovered, "minecraft_version", "1.21");
    assert_eq!(inventory(fixture.repository())?, before);
    Ok(())
}
