use crate::git_fixture;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::catalog_owned_project::test_fixture::JAVA;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_INPUT;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_OUTPUT;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::core_inputs::authored_input_path;
use crate::source_projection::named_root::catalog_projection_root;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use eyre::Result;
use std::fs;
use std::io;

#[test]
fn retained_recheck_refuses_same_size_preserved_timestamp_content_edits() -> Result<()> {
    for authored in [true, false] {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, "dev");
        let root = fixture.publish(&key);
        let checked = fixture.collect(&key)?.check_current()?;
        checked.recheck()?;
        assert_eq!(
            fixture.collect(&key)?.check_current()?.receipt(),
            checked.receipt()
        );
        let path = if authored {
            fixture.temp.path().join(CORE_ROOT).join(JAVA)
        } else {
            root.join(JAVA)
        };
        let before = fs::metadata(&path)?;
        let mut bytes = fs::read(&path)?;
        bytes[0] ^= 1;
        fs::write(&path, &bytes)?;
        fs::OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_times(fs::FileTimes::new().set_modified(before.modified()?))?;
        assert_eq!(fs::metadata(&path)?.len(), before.len());
        assert_eq!(fs::metadata(&path)?.modified()?, before.modified()?);
        assert!(checked.recheck().is_err());
        assert_eq!(fs::read(path)?, bytes);
        assert!(!root.join("build").exists());
    }
    Ok(())
}

#[test]
fn retained_development_preparation_refreshes_ignored_disposable_outputs() -> Result<()> {
    let fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "dev");
    let checked = fixture.collect(&key)?.prepare_development()?;
    checked.recheck()?;
    let changed = checked.project_root().join(JAVA);
    let expected = fs::read(&changed)?;
    fs::write(&changed, b"class ContributorEdit {}\n")?;
    assert!(checked.recheck().is_err());
    fixture.collect(&key)?.prepare_development()?.recheck()?;
    assert_eq!(fs::read(changed)?, expected);
    Ok(())
}

#[test]
fn retained_development_preparation_refuses_release_and_changed_authored_input_before_writes()
-> Result<()> {
    for environment in ["release", "dev"] {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, environment);
        let collected = fixture.collect(&key)?;
        let root = catalog_projection_root(
            &collected.loaded.repo_root,
            &collected.loaded.catalog,
            &key,
            &collected.artifacts,
        )?;
        if environment == "dev" {
            fs::write(
                fixture.temp.path().join(CORE_ROOT).join(JAVA),
                b"class ChangedDuringPreparation {}\n",
            )?;
        }
        assert!(!root.exists());
        drop(collected.prepare_development().unwrap_err());
        assert!(!root.exists());
    }
    Ok(())
}

#[test]
fn collection_and_checked_handle_refuse_changed_snapshots_without_writes() -> Result<()> {
    for relative in [
        format!("{CORE_ROOT}/{JAVA}"),
        CATALOG_PATH.to_owned(),
        authored_input_path(ROLE_INPUT),
    ] {
        let fixture = Fixture::new_for_target("1.19.2");
        let key = Fixture::key(0, "release");
        let root = fixture.publish(&key);
        let collected = fixture.collect(&key)?;
        let checked = fixture.collect(&key)?.check_current()?;
        let path = fixture.temp.path().join(&relative);
        let mut changed = fs::read(&path)?;
        changed.extend_from_slice(b" \n");
        fs::write(&path, &changed)?;
        if relative == CATALOG_PATH {
            drop(collected.check_current().unwrap_err());
        } else {
            drop(fixture.collect(&key)?.check_current().unwrap_err());
        }
        assert!(checked.recheck().is_err());
        assert_eq!(fs::read(path)?, changed);
        assert!(!root.join("build").exists());
    }
    for relative in [JAVA, ROLE_OUTPUT] {
        let fixture = Fixture::new();
        let key = Fixture::key(0, "release");
        let root = fixture.publish(&key);
        let checked = fixture.collect(&key)?.check_current()?;
        let path = root.join(relative);
        let mut changed = fs::read(&path)?;
        changed.extend_from_slice(b" \n");
        fs::write(&path, &changed)?;
        assert!(checked.recheck().is_err());
        assert_eq!(fs::read(path)?, changed);
        assert!(!root.join("build").exists());
    }
    Ok(())
}

#[test]
fn missing_sources_and_unowned_output_collision_refuse_without_repair() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    let root = fixture.publish(&key);
    fs::remove_file(root.join(JAVA))?;
    let error = fixture.collect(&key)?.check_current().unwrap_err();
    assert!(error.to_string().contains(JAVA), "{error:?}");
    assert!(
        error.chain().any(|cause| cause
            .downcast_ref::<io::Error>()
            .is_some_and(|cause| cause.kind() == io::ErrorKind::NotFound)),
        "{error:?}"
    );
    assert!(!root.join(JAVA).exists());
    let fixture = Fixture::new();
    let root = fixture.publish(&key);
    assert!(!root.join(".sfm-source-projection-manifest.json").exists());
    fixture.collect(&key)?.check_current()?;
    Ok(())
}

#[test]
fn catalog_owner_and_destination_policy_do_not_follow_key_spelling() -> Result<()> {
    let fixture = Fixture::new();
    for key in [
        "unknown",
        "../escape",
        "published/nested/slot-0/child",
        "C:/outside",
    ] {
        drop(fixture.collect(key).unwrap_err());
    }
    let key = Fixture::key(0, "dev");
    let root = fixture.publish(&key);
    fs::write(fixture.temp.path().join(".gitignore"), "")?;
    drop(fixture.collect(&key)?.check_current().unwrap_err());
    assert!(root.join(JAVA).exists());
    let fixture = Fixture::new();
    let root = fixture.publish(&key);
    git_fixture::stage_forced(fixture.temp.path(), &root.join(JAVA));
    drop(fixture.collect(&key)?.check_current().unwrap_err());
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    fixture.publish(&key);
    fs::write(
        fixture.temp.path().join(".gitignore"),
        "/platform/minecraft/projections/\n",
    )?;
    drop(fixture.collect(&key)?.check_current().unwrap_err());
    Ok(())
}

#[test]
fn source_case_aliases_are_refused_before_case_insensitive_file_reads() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    let root = fixture.publish(&key);
    fs::rename(root.join(JAVA), root.join("src/main/java/shared.java"))?;
    drop(fixture.collect(&key)?.check_current().unwrap_err());
    let fixture = Fixture::new();
    let root = fixture.publish(&key);
    fs::rename(root.join("src"), root.join("SRC"))?;
    drop(fixture.collect(&key)?.check_current().unwrap_err());
    Ok(())
}
