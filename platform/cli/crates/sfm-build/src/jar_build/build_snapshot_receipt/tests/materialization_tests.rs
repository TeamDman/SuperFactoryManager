use super::super::BuildSnapshotReceipt;
use super::super::owned_paths::ensure_owned_directory;
#[cfg(windows)]
use super::super::snapshot_file_io::read_bounded;
use super::fixtures::java;
use super::fixtures::project;
use super::fixtures::publish;
use eyre::Result;
use std::fs;

#[cfg(windows)]
#[test]
fn long_windows_paths_publish_recheck_and_materialize_exact_outputs() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-long-paths")?;
    let relative = format!("{}/{}/Deep.class", "a".repeat(96), "b".repeat(96));
    let class = cache.join("project/classes").join(&relative);
    fs::create_dir_all(class.parent().unwrap())?;
    fs::write(&class, b"long nested class fixture")?;
    let receipt = publish(&minecraft, &cache)?;
    let captured = receipt.snapshot_dir.join("project/classes").join(&relative);
    assert!(captured.as_os_str().len() > 260);
    assert_eq!(read_bounded(&captured, 1024)?, b"long nested class fixture");
    let output = minecraft
        .join("build/sfm-runtime/slots/9001/launches")
        .join(format!("session-{}", "c".repeat(144)))
        .join("mod");
    receipt.materialize_roots(&output, &["classes", "staged-resources"])?;
    assert_eq!(
        read_bounded(&output.join(&relative), 1024)?,
        b"long nested class fixture"
    );
    assert_eq!(
        read_bounded(&output.join("config.txt"), 1024)?,
        b"main resource"
    );
    assert_eq!(
        BuildSnapshotReceipt::load(&receipt.receipt_path(), &minecraft)?,
        receipt
    );
    receipt.recheck()?;
    Ok(())
}

#[test]
fn publishes_and_loads_exact_outputs_without_test_classes() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    fs::create_dir_all(cache.join("project/test/classes"))?;
    fs::write(
        cache.join("project/test/classes/Unit.class"),
        b"unit fixture",
    )?;
    let receipt = publish(&minecraft, &cache)?;
    let loaded = BuildSnapshotReceipt::load(
        &cache.join("state/latest-successful-build.json"),
        &minecraft,
    )?;
    assert_eq!(receipt, loaded);
    assert_eq!(receipt.java().executable, java(&minecraft).executable);
    assert_eq!(
        receipt.class_directories()?,
        vec![receipt.snapshot_dir.join("project/classes")]
    );
    assert!(!receipt.snapshot_dir.join("project/test").exists());
    assert!(
        receipt
            .directories
            .contains("project/staged-resources/empty")
    );
    Ok(())
}

#[test]
fn materializes_in_order_and_never_reuses_an_existing_session_root() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    fs::create_dir_all(cache.join("project/gametest/resources"))?;
    fs::write(
        cache.join("project/gametest/resources/config.txt"),
        b"gametest override",
    )?;
    let receipt = publish(&minecraft, &cache)?;
    let output = cache.join("sessions/one/mod-root");
    receipt.materialize_roots(
        &output,
        &["classes", "staged-resources", "gametest/resources"],
    )?;
    assert_eq!(fs::read(output.join("config.txt"))?, b"gametest override");
    assert_eq!(
        fs::read(output.join("example/Main.class"))?,
        b"main class fixture"
    );
    assert!(output.join("empty").is_dir());
    assert!(receipt.materialize_roots(&output, &["classes"]).is_err());
    Ok(())
}

#[test]
fn materializes_into_checked_empty_persistent_runtime_slot() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let output = minecraft.join("build/sfm-runtime/slots/2/launches/session-fixture/mod");
    ensure_owned_directory(&minecraft, &output)?;
    assert!(receipt.has_root("classes"));
    assert!(!receipt.has_root("gametest/classes"));
    assert!(!receipt.has_root("test/classes"));
    receipt.materialize_roots(&output, &["classes", "staged-resources"])?;
    assert_eq!(
        fs::read(output.join("example/Main.class"))?,
        b"main class fixture"
    );
    assert!(receipt.materialize_roots(&output, &["classes"]).is_err());
    receipt.recheck()?;
    Ok(())
}
