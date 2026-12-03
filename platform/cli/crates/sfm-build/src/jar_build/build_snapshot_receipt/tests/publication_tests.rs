use super::super::BuildSnapshotPublicationRequest;
use super::super::BuildSnapshotReceipt;
use super::super::owned_paths::canonical_directory;
use super::super::owned_paths::ensure_owned_directory;
use super::super::snapshot_file_io::read_bounded;
use super::super::snapshot_inventory::MAX_FILE_BYTES;
use super::super::snapshot_inventory::MAX_TOTAL_BYTES;
use super::super::snapshot_inventory::add_bytes;
use super::fixtures::java;
use super::fixtures::project;
use super::fixtures::publish;
use crate::cancellation::CancellationToken;
use eyre::Result;
use std::fs;
use std::path::Path;
use std::sync::Barrier;
use std::thread;

#[test]
fn shared_compiler_outputs_publish_only_to_projection_owned_runtime_snapshot() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, original_cache) = project(temporary.path(), "projection-a")?;
    let source_cache = temporary
        .path()
        .join("shared/projects/checked-source-identity");
    let source_project = source_cache.join("project");
    for relative in ["classes/example/Main.class", "staged-resources/config.txt"] {
        let output = source_project.join(relative);
        fs::create_dir_all(output.parent().unwrap())?;
        fs::copy(original_cache.join("project").join(relative), output)?;
    }
    let snapshot_cache = minecraft.join("build/sfm-runtime-native");
    ensure_owned_directory(&minecraft, &snapshot_cache)?;
    let publish = |project_dir: &Path| {
        BuildSnapshotReceipt::publish_from_source_cache_cancellable(
            BuildSnapshotPublicationRequest {
                minecraft_dir: &minecraft,
                cache_dir: &snapshot_cache,
                source_cache_dir: &source_cache,
                minecraft_version: "1.19.2",
                java: &java(&minecraft),
                project_dir,
                identities: ("sdk-fixture", "fixture-runtime-contract"),
            },
            &CancellationToken::new(),
        )
    };
    let receipt = publish(&source_project)?;
    assert_eq!(receipt.cache_dir, canonical_directory(&snapshot_cache)?);
    assert!(receipt.snapshot_dir.starts_with(&snapshot_cache));
    assert!(!source_cache.join("build-snapshots").exists());
    assert_eq!(
        read_bounded(
            &receipt
                .snapshot_dir
                .join("project/classes/example/Main.class"),
            1024
        )?,
        b"main class fixture"
    );
    receipt.recheck()?;
    let reused = publish(&source_project)?;
    // Reuse is currently a Windows held-source optimization. Other
    // platforms publish another independently verified append-only copy.
    if cfg!(windows) {
        assert_eq!(reused.snapshot_dir, receipt.snapshot_dir);
    } else {
        assert_ne!(reused.snapshot_dir, receipt.snapshot_dir);
    }
    assert_eq!(reused.files, receipt.files);
    assert_eq!(reused.directories, receipt.directories);
    reused.recheck()?;
    assert_eq!(
        fs::read_dir(snapshot_cache.join("build-snapshots"))?.count(),
        if cfg!(windows) { 1 } else { 2 }
    );
    fs::write(
        source_project.join("classes/example/Main.class"),
        b"changed class",
    )?;
    let changed = publish(&source_project)?;
    assert_ne!(changed.snapshot_dir, receipt.snapshot_dir);
    assert_eq!(
        fs::read_dir(snapshot_cache.join("build-snapshots"))?.count(),
        if cfg!(windows) { 2 } else { 3 }
    );
    fs::write(
        changed
            .snapshot_dir
            .join("project/classes/example/Main.class"),
        b"damaged snapshot",
    )?;
    assert!(changed.recheck().is_err());
    let trusted = publish(&source_project)?;
    if cfg!(windows) {
        assert_eq!(trusted.snapshot_dir, changed.snapshot_dir);
    } else {
        assert_ne!(trusted.snapshot_dir, changed.snapshot_dir);
        trusted.recheck()?;
        trusted.materialize_roots(
            &snapshot_cache.join("sessions/fresh/mod-root"),
            &["classes"],
        )?;
    }
    let session = snapshot_cache.join("sessions/damaged/mod-root");
    assert!(changed.materialize_roots(&session, &["classes"]).is_err());
    fs::write(
        source_project.join("classes/example/Main.class"),
        b"newer class",
    )?;
    let rebuilt = publish(&source_project)?;
    assert_ne!(rebuilt.snapshot_dir, changed.snapshot_dir);
    rebuilt.recheck()?;
    assert_eq!(
        fs::read_dir(snapshot_cache.join("build-snapshots"))?.count(),
        if cfg!(windows) { 3 } else { 5 }
    );
    drop(publish(&original_cache.join("project")).unwrap_err());
    Ok(())
}

#[test]
fn moved_projection_cannot_admit_path_bound_snapshot_receipt() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-original")?;
    let receipt = publish(&minecraft, &cache)?;
    let old_root = temporary.path().join("projection-original");
    let moved_root = temporary.path().join("projection-moved");
    fs::rename(&old_root, &moved_root)?;
    let moved_receipt = moved_root
        .join("build/sfm-toolchain/native-project/fixture/build-snapshots")
        .join(&receipt.snapshot_id)
        .join("receipt.json");
    let moved_latest = moved_root
        .join("build/sfm-toolchain/native-project/fixture/state/latest-successful-build.json");
    drop(BuildSnapshotReceipt::load(&moved_receipt, &moved_root).unwrap_err());
    drop(BuildSnapshotReceipt::load(&moved_latest, &moved_root).unwrap_err());
    Ok(())
}

#[test]
fn concurrent_latest_reader_never_admits_partial_receipt() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-concurrent")?;
    let receipt = publish(&minecraft, &cache)?;
    let latest = cache.join("state/latest-successful-build.json");
    let raw = receipt.json_bytes()?;
    let barrier = Barrier::new(2);
    thread::scope(|scope| -> Result<()> {
        let reader = scope.spawn(|| -> Result<()> {
            barrier.wait();
            let mut accepted = 0;
            for _ in 0..32 {
                // A replacement between the checked read and path-identity
                // recheck may reject this attempt, but must never admit it.
                if let Ok(found) = BuildSnapshotReceipt::load(&latest, &minecraft) {
                    assert_eq!(found.snapshot_id, receipt.snapshot_id);
                    accepted += 1;
                }
                thread::yield_now();
            }
            assert!(accepted > 0, "no complete receipt was observed");
            Ok(())
        });
        barrier.wait();
        for _ in 0..32 {
            receipt.publish_latest(&raw, &CancellationToken::new())?;
        }
        reader.join().expect("snapshot reader thread panicked")?;
        Ok(())
    })?;
    Ok(())
}

#[cfg(windows)]
#[test]
fn long_windows_latest_path_publishes_atomically() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-latest")?;
    let mut receipt = publish(&minecraft, &cache)?;
    let padding = 240usize
        .checked_sub(cache.as_os_str().len() + 1)
        .expect("fixture cache path must fit below the Windows legacy limit");
    let long_cache = cache.join("x".repeat(padding));
    fs::create_dir_all(&long_cache)?;
    receipt.cache_dir = canonical_directory(&long_cache)?;
    let latest = long_cache.join("state/latest-successful-build.json");
    assert!(latest.as_os_str().len() > 260);
    let token = CancellationToken::new();
    receipt.publish_latest(b"first", &token)?;
    assert_eq!(read_bounded(&latest, 64)?, b"first");
    receipt.publish_latest(b"second", &token)?;
    assert_eq!(read_bounded(&latest, 64)?, b"second");
    Ok(())
}

#[test]
fn failed_candidate_preserves_success_and_live_materialization() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let latest = cache.join("state/latest-successful-build.json");
    let original = fs::read(&latest)?;
    let live = cache.join("sessions/live/mod-root");
    receipt.materialize_roots(&live, &["classes"])?;
    fs::remove_file(cache.join("project/classes/example/Main.class"))?;
    drop(publish(&minecraft, &cache).unwrap_err());
    assert_eq!(fs::read(&latest)?, original);
    assert_eq!(
        fs::read(live.join("example/Main.class"))?,
        b"main class fixture"
    );
    receipt.recheck()?;
    Ok(())
}

#[test]
fn cancelled_candidate_and_final_publication_preserve_latest_success() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let latest = cache.join("state/latest-successful-build.json");
    let original = fs::read(&latest)?;
    let token = CancellationToken::new();
    token.request_cancel("fixture cancelled before publication");
    drop(
        BuildSnapshotReceipt::publish_cancellable(
            &minecraft,
            &cache,
            "1.19.2",
            &java(&minecraft),
            &cache.join("project"),
            ("sdk-fixture", "fixture-runtime-contract"),
            &token,
        )
        .unwrap_err(),
    );
    assert!(
        receipt
            .publish_latest(b"must never replace success", &token)
            .is_err()
    );
    assert_eq!(fs::read(&latest)?, original);
    receipt.recheck()?;
    Ok(())
}

#[test]
fn rejects_oversized_candidate_without_changing_latest_success() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let (minecraft, cache) = project(temporary.path(), "projection-a")?;
    let receipt = publish(&minecraft, &cache)?;
    let latest = cache.join("state/latest-successful-build.json");
    let original = fs::read(&latest)?;
    let oversized = cache.join("project/classes/Large.class");
    fs::File::create(&oversized)?.set_len(MAX_FILE_BYTES + 1)?;
    drop(publish(&minecraft, &cache).unwrap_err());
    assert_eq!(fs::read(&latest)?, original);
    drop(read_bounded(&oversized, MAX_FILE_BYTES).unwrap_err());
    receipt.recheck()?;
    let mut total = MAX_TOTAL_BYTES;
    assert!(add_bytes(&mut total, 1).is_err());
    Ok(())
}
