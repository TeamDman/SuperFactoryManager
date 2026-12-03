use super::super::BuildSnapshotReceipt;
use super::fixtures::project;
use super::fixtures::publish;
use eyre::Result;
use std::fs;
use std::sync::Barrier;
use std::thread;

#[test]
fn managed_reuse_or_fresh_copy_preserves_checks_and_source_edits_invalidate() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let old = publish(&minecraft, &cache)?;
    let changed = old.snapshot_dir.join("project/classes/example/Main.class");
    fs::write(&changed, b"corrupted old snapshot")?;
    assert!(old.recheck().is_err());
    let trusted = publish(&minecraft, &cache)?;
    if cfg!(windows) {
        assert_eq!(old.snapshot_dir, trusted.snapshot_dir);
    } else {
        assert_ne!(old.snapshot_dir, trusted.snapshot_dir);
        trusted.recheck()?;
        trusted.materialize_roots(&cache.join("sessions/fresh/mod-root"), &["classes"])?;
    }
    assert!(
        old.materialize_roots(&cache.join("sessions/damaged/mod-root"), &["classes"])
            .is_err()
    );
    fs::write(
        cache.join("project/classes/example/Main.class"),
        b"edited class fixture",
    )?;
    let fresh = publish(&minecraft, &cache)?;
    assert_ne!(old.snapshot_dir, fresh.snapshot_dir);
    assert_eq!(fs::read(&changed)?, b"corrupted old snapshot");
    fresh.recheck()?;
    assert_eq!(
        fs::read(
            fresh
                .snapshot_dir
                .join("project/classes/example/Main.class")
        )?,
        b"edited class fixture"
    );
    Ok(())
}

#[test]
fn same_minecraft_version_has_disjoint_projection_snapshots_and_success_state() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (first_minecraft, first_cache) = project(temporary.path(), "projection-a")?;
    let (second_minecraft, second_cache) = project(temporary.path(), "projection-b")?;
    let barrier = Barrier::new(2);
    let (first, second) = thread::scope(|scope| {
        let first = scope.spawn(|| {
            barrier.wait();
            publish(&first_minecraft, &first_cache)
        });
        let second = scope.spawn(|| {
            barrier.wait();
            publish(&second_minecraft, &second_cache)
        });
        (
            first.join().expect("first publisher panicked"),
            second.join().expect("second publisher panicked"),
        )
    });
    let first = first?;
    let second = second?;
    assert_eq!(first.minecraft_version, second.minecraft_version);
    assert!(!first.snapshot_dir.starts_with(&second_minecraft));
    assert!(!second.snapshot_dir.starts_with(&first_minecraft));
    drop(BuildSnapshotReceipt::load(&first.receipt_path(), &second_minecraft).unwrap_err());
    first.recheck()?;
    second.recheck()?;
    Ok(())
}
