use super::super::catalog_owned_project_receipt::CatalogOwnedProjectReceipt;
use super::super::catalog_owned_project_receipt::LEGACY_RECEIPT_SCHEMA;
use super::super::catalog_owned_project_receipt::RECEIPT_SCHEMA;
#[cfg(test)]
use super::super::checked_input_reader::read_checked;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::catalog_owned_project::test_fixture::JAVA;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_OUTPUT;
use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use crate::source_projection::native_project_target::NativeProjectFile;
use crate::source_projection::native_project_target::NativeProjectReceipt;
use crate::source_projection::native_project_target::NativeValidationStatus;
use crate::source_projection::native_project_target::preflight_native_project;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use crate::source_projection::provenance::sha256;
use crate::toolchain_lockfile_schema;
use eyre::Result;
use std::fs;

#[test]
fn opaque_lock_bytes_and_original_native_v4_receipt_are_not_rewritten() -> Result<()> {
    let fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "release");
    fs::write(
        fixture.source("sfm-toolchain.lock.json"),
        projected_test_lock("1.19.2", 4),
    )?;
    let root = fixture.publish(&key);
    let old = preflight_native_project(
        fixture.temp.path(),
        fixture.temp.path(),
        &key,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    let receipt_before = old.receipt.to_json()?;
    let provenance_before = fs::read(root.join(JAVA))?;
    let checked = fixture.collect(&key)?.check_current()?;
    assert_eq!(
        checked
            .selected_input("sfm-toolchain.lock.json")?
            .require_exact_copy()?,
        projected_test_lock("1.19.2", 4)
    );
    let document = toolchain_lockfile_schema::parse_document(str::from_utf8(
        projected_test_lock("1.19.2", 4),
    )?)?;
    let lock = document.into_v4();
    let profile = NATIVE_DEPENDENCY_PROFILE;
    let owned = checked.receipt();
    let mapped = NativeProjectReceipt {
        schema: "sfm:native_project_preflight@2".to_owned(),
        compilation: NativeValidationStatus::NotPerformed,
        release_compatibility: NativeValidationStatus::NotPerformed,
        projection_key: owned.projection_key.clone(),
        environment: owned.environment,
        target_id: owned.target_id.clone(),
        minecraft_version: owned.minecraft_version.clone(),
        java_major: owned.java_major,
        loader: owned.loader.clone(),
        context_identity: owned.context_identity.clone(),
        project_dir: owned.project_dir.clone(),
        dependency_profile: profile.to_owned(),
        catalog_sha256: owned.catalog_sha256.clone(),
        feature_definitions_sha256: owned.feature_definitions_sha256.clone(),
        authored_source_inventory_sha256: owned.authored_source_inventory_sha256.clone(),
        lockfile_sha256: sha256(
            checked
                .selected_input("sfm-toolchain.lock.json")?
                .output_bytes(),
        ),
        effective_dependencies_sha256: sha256(
            facet_json::to_string(&lock.effective_lockfile(profile)?)?.as_bytes(),
        ),
        effective_source_exclusions_sha256: sha256(
            facet_json::to_string(&lock.effective_source_excludes(profile)?)?.as_bytes(),
        ),
        files: owned
            .files
            .iter()
            .map(|(output, file)| {
                (
                    output.clone(),
                    NativeProjectFile {
                        authored_input: file.authored_input.clone(),
                        source_sha256: file.source_sha256.clone(),
                        output_sha256: file.output_sha256.clone(),
                    },
                )
            })
            .collect(),
    };
    assert_eq!(mapped.to_json()?, receipt_before);
    assert_eq!(mapped.cache_identity()?, old.cache_identity);
    assert_eq!(old.receipt.to_json()?, receipt_before);
    assert_eq!(fs::read(root.join(JAVA))?, provenance_before);
    old.recheck()?;
    assert!(!old.cache_dir.exists());
    Ok(())
}

#[test]
fn authored_membership_changes_and_bounded_reads_refuse_before_preparation() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    let root = fixture.publish(&key);
    let checked = fixture.collect(&key)?.check_current()?;
    let added = fixture.source("src/main/resources/new-owner.bin");
    fs::write(&added, [0, 255])?;
    drop(fixture.collect(&key)?.check_current().unwrap_err());
    assert!(checked.recheck().is_err());
    assert!(!root.join("src/main/resources/new-owner.bin").exists());
    assert_eq!(fs::read(added)?, [0, 255]);
    drop(read_checked(&root, ROLE_OUTPUT, 1).unwrap_err());
    assert!(!root.join("build").exists());
    Ok(())
}

#[test]
fn shared_fixture_role_override_preserves_other_target_selection() -> Result<()> {
    let mut fixture = Fixture::new();
    let before = fixture.collect(&Fixture::key(1, "release"))?;
    fixture.set_project_file_for(
        "1.19.2",
        ROLE_OUTPUT,
        ROLE_OUTPUT,
        b"// target-scoped replacement\n",
        false,
    )?;
    let changed = fixture.collect(&Fixture::key(0, "release"))?;
    assert_eq!(
        changed.output_bytes(ROLE_OUTPUT)?,
        b"// target-scoped replacement\n"
    );
    let unchanged = fixture.collect(&Fixture::key(1, "release"))?;
    assert_eq!(
        unchanged.output_bytes(ROLE_OUTPUT)?,
        before.output_bytes(ROLE_OUTPUT)?
    );
    assert_eq!(
        unchanged.artifacts()[ROLE_OUTPUT].source_path,
        before.artifacts()[ROLE_OUTPUT].source_path
    );
    assert!(
        fixture
            .set_project_file_for(
                "1.19.2",
                ROLE_OUTPUT,
                "different.gradle",
                b"// mismatched source\n",
                false,
            )
            .is_err()
    );
    assert_eq!(
        fixture
            .collect(&Fixture::key(1, "release"))?
            .output_bytes(ROLE_OUTPUT)?,
        before.output_bytes(ROLE_OUTPUT)?
    );
    Ok(())
}

#[test]
fn inventory_receipts_preserve_v1_evidence_and_write_one_digest_in_v2() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    fixture.publish(&key);
    let checked = fixture.collect(&key)?.check_current()?;
    let current = facet_json::to_string(checked.receipt())?;
    assert!(!current.contains(r#""project_inputs_sha256""#));
    let read: CatalogOwnedProjectReceipt = facet_json::from_str(&current)?;
    assert_eq!(&read, checked.receipt());

    // Before the template migration the manifest and authored inventory had distinct digests.
    let old_field = format!(
        r#""project_inputs_sha256":"{}","#,
        sha256(b"archived manifest")
    );
    let with_old_field = current.replace(
        r#""authored_source_inventory_sha256""#,
        &format!(r#"{old_field}"authored_source_inventory_sha256""#),
    );
    let legacy = with_old_field.replace(RECEIPT_SCHEMA, LEGACY_RECEIPT_SCHEMA);
    let archived: CatalogOwnedProjectReceipt = facet_json::from_str(&legacy)?;
    assert_eq!(facet_json::to_string(&archived)?, legacy);
    facet_json::from_str::<CatalogOwnedProjectReceipt>(&with_old_field).unwrap_err();
    let missing = current.replace(RECEIPT_SCHEMA, LEGACY_RECEIPT_SCHEMA);
    facet_json::from_str::<CatalogOwnedProjectReceipt>(&missing).unwrap_err();
    Ok(())
}

#[test]
fn ownership_fingerprint_binds_context_metadata_provenance_and_source_inventory() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    fixture.publish(&key);
    let checked = fixture.collect(&key)?.check_current()?;
    let original = checked.ownership_identity()?;
    for field in 0..7 {
        let mut receipt = checked.receipt().clone();
        match field {
            0 => receipt.projection_key.push_str("-other"),
            1 => receipt.environment = ProjectionEnvironment::Dev,
            2 => receipt.context_identity.push('0'),
            3 => receipt.catalog_sha256.push('0'),
            4 => receipt.feature_definitions_sha256.push('0'),
            5 => receipt.authored_source_inventory_sha256.push('0'),
            _ => receipt.generated_source_inventory_sha256.push('0'),
        }
        assert_ne!(
            sha256(facet_json::to_string(&receipt)?.as_bytes()),
            original
        );
    }
    Ok(())
}
