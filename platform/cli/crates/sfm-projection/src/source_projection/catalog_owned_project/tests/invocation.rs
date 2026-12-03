use super::super::collected_catalog_project::collect_catalog_project_from_metadata;
#[cfg(test)]
use super::super::collected_catalog_project::collect_development_invocation;
#[cfg(any(test, feature = "test-fixtures"))]
use super::super::source_check_observation;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::catalog_owned_project::test_fixture::JAVA;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use eyre::Result;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

#[test]
fn development_invocation_check_admission_distinguishes_strict_verified_and_skipped() -> Result<()>
{
    let fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "dev");
    let strict = fixture.collect(&key)?.prepare_development()?;
    assert!(!strict.uses_invocation_source_checks());
    strict.recheck()?;
    for skipped in [false, true] {
        let fixture = Fixture::new_for_target("1.19.2");
        let collected =
            collect_development_invocation(fixture.repository(), fixture.repository(), &key)?;
        let invocation = collected.prepare_development_invocation(skipped)?;
        assert!(invocation.uses_invocation_source_checks());
    }
    Ok(())
}

#[test]
fn development_invocation_verifies_once_or_skips_but_public_recheck_stays_strict() -> Result<()> {
    for skip in [false, true] {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, "dev");
        let checks = Rc::new(RefCell::new(Vec::new()));
        let observed = Rc::clone(&checks);
        let _observer = source_check_observation::install(move |check| {
            observed.borrow_mut().push(check);
        });
        let collected =
            collect_development_invocation(fixture.repository(), fixture.repository(), &key)?;
        assert!(
            checks.borrow().is_empty(),
            "collection must only read/render"
        );
        let project = collected.prepare_development_invocation(skip)?;
        let expected = if skip {
            vec![]
        } else {
            vec!["check_current", "authored"]
        };
        assert_eq!(*checks.borrow(), expected);
        assert_eq!(
            project.receipt().scope,
            if skip {
                "unverified_development_input_snapshot"
            } else {
                "read_only_selected_input_ownership_not_native_build"
            }
        );
        // Later CLI gates intentionally retain the admitted snapshot. A
        // separately requested public check must still observe this edit.
        fs::write(project.project_root().join(JAVA), b"changed output")?;
        for _ in 0..3 {
            project.recheck_for_invocation()?;
        }
        assert_eq!(*checks.borrow(), expected);
        assert!(project.recheck().is_err());
    }
    Ok(())
}

#[test]
#[cfg(any(windows, target_os = "linux"))]
fn release_invocation_reads_once_without_locking_files_and_rejects_drift_on_admission() -> Result<()>
{
    let fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "release");
    let root = fixture.publish(&key);
    let metadata = CatalogProjectMetadata::load(CoreCatalog::load(
        fixture.repository(),
        fixture.repository(),
    )?)?;
    let checks = Rc::new(RefCell::new(Vec::new()));
    let observed = Rc::clone(&checks);
    let _scope = source_check_observation::install(move |event| observed.borrow_mut().push(event));
    let admit = || {
        collect_catalog_project_from_metadata(&metadata, &key, false)?.admit_release_invocation()
    };
    let project = admit()?;
    for _ in 0..400 {
        project.recheck_for_invocation()?;
    }
    assert_eq!(&*checks.borrow(), &["generated"]);
    let selected = root.join(JAVA);
    let previous = fs::read(&selected)?;
    let mut changed = previous.clone();
    changed[0] ^= 1;
    // Admission verifies once without locking every source file on disk.
    fs::write(&selected, &changed)?;
    assert!(
        project.recheck().is_err(),
        "explicit public recheck still catches drift"
    );
    drop(project);
    assert!(
        admit().is_err(),
        "changed input must fail the next admission"
    );
    fs::write(&selected, previous)?;
    let _reopened = admit()?;
    Ok(())
}

#[test]
fn initial_development_check_detects_catalog_edit_while_explicit_skip_omits_it() -> Result<()> {
    for skip in [false, true] {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, "dev");
        let collected =
            collect_development_invocation(fixture.repository(), fixture.repository(), &key)?;
        let catalog_path = fixture.repository().join(CATALOG_PATH);
        let mut changed = fs::read(&catalog_path)?;
        changed.extend_from_slice(b"\n");
        fs::write(&catalog_path, &changed)?;
        let result = collected.prepare_development_invocation(skip);
        if skip {
            let project = result?;
            assert_eq!(
                project.receipt().scope,
                "unverified_development_input_snapshot"
            );
        } else {
            let error = result.unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("catalog authored metadata or source inventory changed"),
                "{error:?}"
            );
        }
    }
    Ok(())
}
