use super::super::native_sdk_selection::preflight_native_sdk_home;
use eyre::Result;
use std::fs;

#[test]
fn named_native_missing_sdk_refuses_before_any_generation() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let missing = directory.path().join("missing-sdk");
    drop(preflight_native_sdk_home(&missing, directory.path()).unwrap_err());
    assert_eq!(fs::read_dir(directory.path())?.count(), 0);
    Ok(())
}

#[test]
fn named_native_sdk_preflight_requires_all_regular_execution_inputs() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let home = directory.path().join("sdk");
    fs::create_dir_all(home.join("bin"))?;
    fs::create_dir_all(home.join("lib"))?;
    let paths = [
        if cfg!(windows) {
            "bin/java.exe"
        } else {
            "bin/java"
        },
        if cfg!(windows) {
            "bin/javac.exe"
        } else {
            "bin/javac"
        },
        "release",
        "lib/modules",
    ];
    for relative in paths {
        drop(preflight_native_sdk_home(&home, directory.path()).unwrap_err());
        fs::write(home.join(relative), b"fixture")?;
    }
    assert_eq!(
        preflight_native_sdk_home(&home, directory.path())?,
        fs::canonicalize(home)?
    );
    Ok(())
}
