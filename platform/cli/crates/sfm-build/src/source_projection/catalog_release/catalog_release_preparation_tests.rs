use super::CatalogReleaseAction;
use super::CatalogReleaseAmendTargets;
use super::CatalogReleasePreparation;
use super::CatalogReleaseProviderRequest;
use super::catalog_release_artifact_fixture::write_fixture_artifact;
use super::catalog_release_compatibility::CatalogReleaseCompatibility;
use super::catalog_release_fixture::CatalogReleaseFixture;
use super::catalog_release_fixture::inventory;
use crate::cancellation::CancellationToken;
use crate::curseforge::CurseforgeGameVersion;
use crate::curseforge::CurseforgeGameVersionId;
use crate::curseforge::CurseforgeGameVersionTypeId;
use crate::git_fixture;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use eyre::Result;
use std::process::Command;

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
fn every_target_prepares_verified_artifact_and_provider_payloads_without_writes() -> Result<()> {
    for (target, upstream) in SUPPORTED_TARGETS {
        let fixture = CatalogReleaseFixture::new(target)?;
        fixture.publish();
        git_fixture::commit(fixture.repository(), "Fixture");
        let jar = "build/libs/review.jar".to_owned();
        write_fixture_artifact(&fixture, &jar)?;
        let providers = CatalogReleaseProviderRequest::from_bytes(
            CatalogReleaseAction::Create,
            &provider_bytes(&fixture)?,
        )?;
        let before = inventory(fixture.repository())?;
        let prepared = CatalogReleasePreparation::prepare(
            &fixture.request(&fixture.key)?,
            &jar,
            &providers,
            &CancellationToken::new(),
        )?;
        let json = facet_json::to_string(&prepared)?;
        assert!(json.contains("\"artifact_readiness\":\"verified_local_native_receipt\""));
        assert!(json.contains("\"create\":"));
        assert!(json.contains("\"publication_authorized\":false"));
        assert!(json.contains("\"remote_state_verified\":false"));
        assert!(json.contains("\"performed\":false"));
        assert!(json.contains("\"created\":false"));
        assert!(json.contains(&format!("\"game_versions\":[\"{upstream}\"]")));
        assert!(json.contains(&format!(
            "Super Factory Manager (SFM)-MC{upstream}-4.35.0.jar"
        )));
        assert!(json.contains(&format!("Super Factory Manager (SFM) MC{upstream} v4.35.0")));
        if target == "1.20.1" {
            assert!(json.contains("\"loaders\":[\"forge\",\"neoforge\"]"));
        }
        assert_eq!(before, inventory(fixture.repository())?);
    }
    Ok(())
}

#[test]
fn amendment_targets_are_explicit_and_create_and_amend_payloads_stay_distinct() -> Result<()> {
    drop(CatalogReleaseAmendTargets::new("latest/version".to_owned(), 42).unwrap_err());
    drop(CatalogReleaseAmendTargets::new("version42".to_owned(), 0).unwrap_err());
    let fixture = CatalogReleaseFixture::new("1.21.0")?;
    fixture.publish();
    git_fixture::commit(fixture.repository(), "Fixture");
    let jar = "build/libs/review.jar".to_owned();
    write_fixture_artifact(&fixture, &jar)?;
    let action = CatalogReleaseAction::Amend(CatalogReleaseAmendTargets::new(
        "version42".to_owned(),
        123,
    )?);
    let providers = CatalogReleaseProviderRequest::from_bytes(action, &provider_bytes(&fixture)?)?;
    let before = inventory(fixture.repository())?;
    let report = CatalogReleasePreparation::prepare(
        &fixture.request(&fixture.key)?,
        &jar,
        &providers,
        &CancellationToken::new(),
    )?;
    let json = facet_json::to_string(&report)?;
    assert!(json.contains("version42"));
    assert!(json.contains("\"fileID\":123"));
    assert!(!json.contains("file_parts"));
    assert!(json.contains("\"amend\":"));
    assert!(json.contains("\"github_tag_name\":"));
    for create_only in ["target_commitish", "draft", "prerelease"] {
        assert!(!json.contains(&format!("\"{create_only}\":")));
    }
    assert_eq!(before, inventory(fixture.repository())?);
    Ok(())
}

#[test]
fn provider_catalog_rejects_duplicate_ids_and_missing_exact_metadata() -> Result<()> {
    let fixture = CatalogReleaseFixture::new("1.19.2")?;
    fixture.publish();
    let mut rows: Vec<CurseforgeGameVersion> = facet_json::from_slice(&provider_bytes(&fixture)?)?;
    rows.push(rows[0].clone());
    drop(
        CatalogReleaseProviderRequest::from_bytes(
            CatalogReleaseAction::Create,
            facet_json::to_string(&rows)?.as_bytes(),
        )
        .unwrap_err(),
    );
    drop(
        CatalogReleaseProviderRequest::from_bytes(CatalogReleaseAction::Create, b"[]").unwrap_err(),
    );
    rows.pop();
    let mut duplicate_name = rows[0].clone();
    duplicate_name.id.0 += 10_000;
    rows.push(duplicate_name);
    let ambiguous = CatalogReleaseProviderRequest::from_bytes(
        CatalogReleaseAction::Create,
        facet_json::to_string(&rows)?.as_bytes(),
    )?;
    let compatibility = CatalogReleaseCompatibility::for_metadata(&fixture.prepare()?)?;
    drop(
        ambiguous
            .resolve_names(&compatibility.curseforge_names)
            .unwrap_err(),
    );
    rows.pop();
    rows.remove(0);
    let incomplete = CatalogReleaseProviderRequest::from_bytes(
        CatalogReleaseAction::Create,
        facet_json::to_string(&rows)?.as_bytes(),
    )?;
    let compatibility = CatalogReleaseCompatibility::for_metadata(&fixture.prepare()?)?;
    drop(
        incomplete
            .resolve_names(&compatibility.curseforge_names)
            .unwrap_err(),
    );
    Ok(())
}

#[test]
fn tag_plan_observes_clean_and_annotated_tag_states_without_changing_refs() -> Result<()> {
    let fixture = CatalogReleaseFixture::new("1.19.2")?;
    fixture.publish();
    git_fixture::commit(fixture.repository(), "Fixture");
    let jar = "build/libs/review.jar";
    write_fixture_artifact(&fixture, jar)?;
    let providers = CatalogReleaseProviderRequest::from_bytes(
        CatalogReleaseAction::Create,
        &provider_bytes(&fixture)?,
    )?;
    // These mutations establish isolated temporary Git data; the operation
    // under test must leave that data, including its existing tag, unchanged.
    let git = |arguments: &[&str]| -> Result<Vec<u8>> {
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=SFM fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "tag.gpgsign=false",
                "-c",
                "core.hooksPath=.git/no-hooks",
            ])
            .args(arguments)
            .current_dir(fixture.repository())
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(output.stdout)
    };
    git_fixture::stage(fixture.repository(), ".");
    git_fixture::commit(fixture.repository(), "Reviewed fixture inputs");
    let before = inventory(fixture.repository())?;
    let prepare = || {
        CatalogReleasePreparation::prepare(
            &fixture.request(&fixture.key)?,
            jar,
            &providers,
            &CancellationToken::new(),
        )
    };
    let first = facet_json::to_string(&prepare()?)?;
    assert!(first.contains("\"working_tree_clean\":true"));
    assert!(first.contains("\"existing_object_id\":null"));
    assert!(!first.contains("\"eligible\":"));
    assert_eq!(before, inventory(fixture.repository())?);
    git(&["tag", "--annotate", "4.35.0", "-m", "Existing fixture tag"])?;
    let tag_object = String::from_utf8(git(&["rev-parse", "refs/tags/4.35.0"])?)?;
    let head = String::from_utf8(git(&["rev-parse", "HEAD"])?)?;
    assert_ne!(
        tag_object, head,
        "annotated tag observation is an object ID, not a peeled commit"
    );
    let before = inventory(fixture.repository())?;
    let second = facet_json::to_string(&prepare()?)?;
    assert!(second.contains(&format!("\"existing_object_id\":\"{}\"", tag_object.trim())));
    assert!(second.contains("\"created\":false"));
    assert_eq!(before, inventory(fixture.repository())?);
    Ok(())
}
