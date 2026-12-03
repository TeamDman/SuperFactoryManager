use super::super::BuildSnapshotReceipt;
use super::super::owned_paths::ensure_owned_directory;
use super::super::owned_paths::safe_relative;
use super::super::snapshot_file_io::read_bounded;
use super::fixtures::project;
use super::fixtures::publish;
#[cfg(windows)]
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
#[cfg(windows)]
use eyre::ensure;
use std::fs;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;

#[test]
fn rejects_mutation_extra_files_and_empty_directories() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let class = receipt
        .snapshot_dir
        .join("project/classes/example/Main.class");
    fs::write(&class, b"changed class fixture")?;
    assert!(receipt.recheck().is_err());
    fs::write(&class, b"main class fixture")?;
    let extra = receipt.snapshot_dir.join("project/classes/Extra.class");
    fs::write(&extra, b"unexpected")?;
    assert!(receipt.recheck().is_err());
    fs::remove_file(extra)?;
    let extra_directory = receipt
        .snapshot_dir
        .join("project/classes/unrecorded-empty");
    fs::create_dir(&extra_directory)?;
    assert!(receipt.recheck().is_err());
    fs::remove_dir(extra_directory)?;
    receipt.recheck()?;
    Ok(())
}

#[test]
fn rejects_unsafe_paths_changed_receipts_and_oversized_inputs() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    for relative in [
        "../escape",
        "C:/escape",
        "classes\\evil",
        "/absolute",
        "empty//part",
        "CON.txt",
        "trailing.",
    ] {
        assert!(safe_relative(relative).is_err(), "{relative}");
    }
    assert!(ensure_owned_directory(&cache, &cache.join("../escape")).is_err());
    assert!(
        receipt
            .materialize_roots(&minecraft.join("outside-cache"), &["classes"])
            .is_err()
    );
    assert!(
        receipt
            .materialize_roots(&cache.join("sessions/test"), &["test/classes"])
            .is_err()
    );
    drop(read_bounded(&receipt.receipt_path(), 1).unwrap_err());
    let mut forged = receipt.clone();
    forged
        .files
        .insert("project/classes/../escape.class".to_owned(), "a".repeat(64));
    assert!(forged.recheck().is_err());
    fs::write(receipt.receipt_path(), b"{} trailing")?;
    assert!(receipt.recheck().is_err());
    drop(BuildSnapshotReceipt::load(&receipt.receipt_path(), &minecraft).unwrap_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn refuses_symlink_sources_snapshot_additions_and_owned_ancestors() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let link = cache.join("project/classes/Linked.class");
    std::os::unix::fs::symlink(cache.join("project/classes/example/Main.class"), &link)?;
    assert!(publish(&minecraft, &cache).is_err());
    fs::remove_file(&link)?;
    std::os::unix::fs::symlink(
        &minecraft,
        receipt.snapshot_dir.join("project/classes/link"),
    )?;
    assert!(receipt.recheck().is_err());
    let ancestor = cache.join("sessions-link");
    std::os::unix::fs::symlink(&minecraft, &ancestor)?;
    assert!(ensure_owned_directory(&cache, &ancestor.join("child")).is_err());
    Ok(())
}

#[cfg(windows)]
#[test]
fn refuses_windows_junction_sources_and_owned_ancestors() -> Result<()> {
    use std::os::windows::process::CommandExt as _;
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let target = cache.join("junction-target");
    fs::create_dir(&target)?;
    let junction = cache
        .join("project/classes/linked")
        .components()
        .collect::<PathBuf>();
    let output = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&junction)
        .arg(&target)
        .creation_flags(0x0800_0000)
        .output()?;
    ensure!(
        output.status.success(),
        "private junction fixture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(is_reparse(&fs::symlink_metadata(&junction)?));
    drop(publish(&minecraft, &cache).unwrap_err());
    assert!(ensure_owned_directory(&cache, &junction.join("child")).is_err());
    let slot = minecraft.join("build/sfm-runtime/slots/2/launches/session-fixture/mod");
    assert!(
        receipt
            .materialize_roots(&junction.join("session"), &["classes"])
            .is_err()
    );
    receipt.materialize_roots(&slot, &["classes"])?;
    receipt.recheck()?;
    Ok(())
}
