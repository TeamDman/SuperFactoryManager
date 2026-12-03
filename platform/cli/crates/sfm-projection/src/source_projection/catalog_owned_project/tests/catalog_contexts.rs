use super::super::catalog_owned_project_receipt::RECEIPT_SCHEMA;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::catalog_owned_project::test_fixture::JAVA;
use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use crate::source_projection::native_project_target::preflight_native_project;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::toolchain_lockfile_schema;
use eyre::Result;
use std::fs;

fn check_catalog_contexts_for_target(slot: usize) -> Result<()> {
    let mut verified = 0;
    let (target, actual) = &SUPPORTED_TARGETS[slot];
    // Each case checks one target's release/dev interpretation. Keep
    // unrelated versions out of its setup; the cross-projection tests
    // below deliberately retain the full multi-target fixture.
    let fixture = Fixture::new_for_target(target);
    for environment in ["release", "dev"] {
        let key = Fixture::key(slot, environment);
        let collected = fixture.collect(&key)?;
        assert_eq!(collected.identity().target_id, *target);
        assert_eq!(collected.context().minecraft_version, *actual);
        assert!(!collected.context().features["review_toggle"]);
        let lock = projected_test_lock(target, 4);
        assert_eq!(collected.output_bytes("sfm-toolchain.lock.json")?, lock);
        drop(collected.check_current().unwrap_err());
        assert!(!fixture.root(&key).exists());
        let root = fixture.publish(&key);
        let manifest_before = fs::read(root.join(JAVA))?;
        let checked = fixture.collect(&key)?.check_current()?;
        assert_eq!(checked.receipt().schema, RECEIPT_SCHEMA);
        assert_eq!(checked.receipt().environment.as_str(), environment);
        assert_eq!(checked.receipt().target_id, *target);
        assert_eq!(checked.receipt().minecraft_version, *actual);
        assert_eq!(
            checked.receipt().project_dir,
            format!("platform/minecraft/projections/{key}")
        );
        assert_eq!(checked.receipt().files.len(), 15);
        assert_eq!(
            checked
                .selected_input("sfm-toolchain.lock.json")?
                .require_exact_copy()?,
            lock
        );
        assert_eq!(
            checked
                .selected_input("src/main/resources/fixture.bin")?
                .output_bytes(),
            &[0, 255, 13, 10]
        );
        checked.recheck()?;
        assert_eq!(fs::read(root.join(JAVA))?, manifest_before);
        assert!(!root.join("build").exists());
        assert!(
            !fixture
                .temp
                .path()
                .join("platform/minecraft/build")
                .exists()
        );
        verified += 1;
    }
    assert_eq!(verified, 2);
    Ok(())
}

// Give libtest independent jobs instead of hiding twenty serial cases in
// one long-running test. Coverage stays explicit and checked against the
// complete supported-target list; cross-target isolation stays separate.
macro_rules! catalog_context_tests {
    ($($name:ident: $slot:literal),+ $(,)?) => {
        $(#[test]
        fn $name() -> Result<()> { check_catalog_contexts_for_target($slot) })+

        #[test]
        fn catalog_context_matrix_covers_every_supported_target() {
            assert_eq!(vec![$($slot),+], (0..SUPPORTED_TARGETS.len()).collect::<Vec<_>>());
        }
    };
}
catalog_context_tests! {
    catalog_contexts_1_19_2: 0,
    catalog_contexts_1_19_4: 1,
    catalog_contexts_1_20: 2,
    catalog_contexts_1_20_1: 3,
    catalog_contexts_1_20_2: 4,
    catalog_contexts_1_20_3: 5,
    catalog_contexts_1_20_4: 6,
    catalog_contexts_1_21: 7,
    catalog_contexts_1_21_1: 8,
    catalog_contexts_26_1_2: 9,
}

#[test]
fn existing_v4_preflight_requires_valid_schema4_lock_before_named_check() -> Result<()> {
    let mut fixture = Fixture::new_for_target("1.19.2");
    fixture.set_project_file_for(
        "1.19.2",
        "sfm-toolchain.lock.json",
        "sfm-toolchain.lock.json",
        b"{\"schema_version\":2}",
        false,
    )?;
    for environment in ["release", "dev"] {
        let key = Fixture::key(0, environment);
        let collected = fixture.collect(&key)?;
        let bytes = collected.output_bytes("sfm-toolchain.lock.json")?;
        assert!(toolchain_lockfile_schema::parse_document(str::from_utf8(bytes)?).is_err());
        drop(
            preflight_native_project(
                fixture.temp.path(),
                fixture.temp.path(),
                &key,
                NATIVE_DEPENDENCY_PROFILE,
            )
            .unwrap_err(),
        );
        assert!(!fixture.root(&key).exists());
    }
    Ok(())
}
