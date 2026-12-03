use super::super::audit_pinned_jbrsdk::audit_pinned_jbrsdk_zip;
use super::super::verified_pinned_jbrsdk::acquire_pinned_jbrsdk_zip_with;
use super::fixtures::pin_for;
use super::fixtures::sdk_zip;
use std::fs;
use std::io::Write as _;

#[test]
fn explicit_audit_detects_modified_cached_java() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let home =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        })
        .unwrap();
    fs::write(home.join("bin/java.exe"), b"evil").unwrap();
    let error = audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap_err();
    assert!(error.to_string().contains("does not match verified ZIP"));
}

#[test]
fn explicit_audit_detects_modified_cached_modules() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let home =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        })
        .unwrap();
    fs::write(home.join("lib/modules"), b"altered modules").unwrap();
    let error = audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap_err();
    assert!(error.to_string().contains("does not match verified ZIP"));
}

#[test]
fn explicit_audit_detects_unexpected_cached_library() {
    let bytes = sdk_zip();
    let pin = pin_for(&bytes);
    let root = tempfile::tempdir().unwrap();
    let home =
        acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, file| {
            file.write_all(&bytes)?;
            Ok(())
        })
        .unwrap();
    fs::write(home.join("lib/extra.dll"), b"unexpected library").unwrap();
    let error = audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap_err();
    assert!(error.to_string().contains("unexpected extra paths"));
}
