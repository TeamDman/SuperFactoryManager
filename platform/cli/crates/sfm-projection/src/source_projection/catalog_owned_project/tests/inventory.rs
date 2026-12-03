use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::catalog_owned_project::test_fixture::ROLE_OUTPUT;
use eyre::Result;
use eyre::ensure;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;
#[cfg(windows)]
use std::process::Command;

#[cfg(unix)]
#[test]
fn generated_src_symlinks_are_refused_even_when_not_owned_inputs() -> Result<()> {
    for directory in [true, false] {
        let fixture = Fixture::new();
        let key = Fixture::key(0, "release");
        let root = fixture.publish(&key);
        let outside = tempfile::tempdir()?;
        if directory {
            symlink(outside.path(), root.join("src/unused-linked-directory"))?;
        } else {
            let file = outside.path().join("fixture.java");
            fs::write(&file, b"class Outside {}")?;
            symlink(&file, root.join("src/unused-linked-file"))?;
        }
        assert!(fixture.collect(&key)?.check_current().is_err());
        assert!(!root.join("build").exists());
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn generated_src_junctions_are_refused_before_traversal() -> Result<()> {
    let fixture = Fixture::new();
    let key = Fixture::key(0, "release");
    let root = fixture.publish(&key);
    let outside = tempfile::Builder::new()
        .prefix("sfm ownership external ")
        .tempdir()?;
    let result = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command",
            "$ownedParent = (Resolve-Path -LiteralPath $env:SFM_OWNED_TEST_PARENT -ErrorAction Stop).ProviderPath; $ownedTarget = (Resolve-Path -LiteralPath $env:SFM_OWNED_TEST_TARGET -ErrorAction Stop).ProviderPath; $ownedPath = Join-Path -Path $ownedParent -ChildPath 'unused-linked-directory'; New-Item -ItemType Junction -Path $ownedPath -Target $ownedTarget -ErrorAction Stop | Out-Null"])
        .env("SFM_OWNED_TEST_PARENT", dunce::canonicalize(root.join("src"))?)
        .env("SFM_OWNED_TEST_TARGET", dunce::canonicalize(outside.path())?)
        .output()?;
    ensure!(
        result.status.success(),
        "junction fixture failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let result = fixture.collect(&key)?.check_current();
    fs::remove_dir(root.join("src/unused-linked-directory"))?;
    drop(result.unwrap_err());
    assert!(fs::read_dir(outside.path())?.next().is_none());
    assert!(!root.join("build").exists());
    Ok(())
}

#[test]
fn all20_changed_outputs_refuse_recheck_and_do_not_touch_other_projection_roots() -> Result<()> {
    let fixture = Fixture::new();
    let mut checked = Vec::new();
    for slot in 0..10 {
        for environment in ["release", "dev"] {
            let key = Fixture::key(slot, environment);
            let root = fixture.publish(&key);
            checked.push((fixture.collect(&key)?.check_current()?, root));
        }
    }
    for (owner, root) in &checked {
        fs::write(root.join(ROLE_OUTPUT), b"contributor role edit")?;
        assert!(owner.recheck().is_err());
        assert_eq!(fs::read(root.join(ROLE_OUTPUT))?, b"contributor role edit");
        assert!(!root.join("build").exists());
    }
    Ok(())
}
