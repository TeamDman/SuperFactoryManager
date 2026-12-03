#![cfg(any(windows, target_os = "linux"))]

use super::*;
use crate::jdk_artifact_cache::acquire_verified_pinned_jbrsdk_zip;
use crate::source_projection::provenance::sha256;
use std::process::Command;
use std::sync::Barrier;
use std::thread;

fn fixture() -> Result<(tempfile::TempDir, PathBuf, PathBuf, PathBuf)> {
    let temporary = tempfile::tempdir()?;
    let base = dunce::canonicalize(temporary.path())?;
    let repository = base.join("repository");
    let project = repository.join("source-project");
    let java = base.join("sdk");
    fs::create_dir(&repository)?;
    fs::create_dir(&project)?;
    fs::create_dir(&java)?;
    Ok((temporary, repository, project, java))
}

fn cache_path(repository: &Path) -> PathBuf {
    repository.parent().unwrap().join("native-cache")
}

#[cfg(windows)]
fn verified_pinned_sdk_fixture() -> Result<(
    tempfile::TempDir,
    PathBuf,
    PathBuf,
    PathBuf,
    JdkPinV4,
    VerifiedPinnedJbrsdk,
)> {
    use sha2::Digest as _;
    use sha2::Sha512;
    use std::io::Cursor;
    use std::io::Write as _;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    let (temporary, repository, source, _) = fixture()?;
    let root = cache_path(&repository);
    let cancel = CancellationToken::new();
    let owner = NativeCacheRoot::acquire_for_source(&root, &repository, &source, &cancel)?;
    let archive_dir = owner.prepare_directory("minecraft-toolchain/jbrsdk/archives", &cancel)?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("sdk/bin/java.exe", &b"java"[..]),
        ("sdk/bin/javac.exe", &b"javac"[..]),
        ("sdk/release", &b"JAVA_VERSION=17.0.14"[..]),
        ("sdk/lib/modules", &b"runtime modules"[..]),
    ] {
        writer.start_file(name, SimpleFileOptions::default())?;
        writer.write_all(bytes)?;
    }
    let zip = writer.finish()?.into_inner();
    let sha = format!("{:x}", Sha512::digest(&zip));
    let pin = JdkPinV4 {
        major: 17,
        vendor: "JetBrains".to_owned(),
        version: "17.0.14".to_owned(),
        build: "b1367.22".to_owned(),
        flavor: "jbrsdk".to_owned(),
        artifacts: vec![JdkArtifactV4 {
            platform: "windows-x64".to_owned(),
            url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip".to_owned(),
            sha512: sha.clone(),
        }],
    };
    fs::write(archive_dir.join(format!("{sha}.zip")), zip)?;
    let image = acquire_verified_pinned_jbrsdk_zip(
        &pin,
        &pin.artifacts[0],
        &root.join("minecraft-toolchain").join("jbrsdk"),
        true,
    )?;
    drop(owner);
    Ok((temporary, repository, source, root, pin, image))
}

#[cfg(windows)]
#[test]
fn native_cache_verified_pinned_sdk_accepts_exact_owned_child_and_holds_reader() -> Result<()> {
    let (_temporary, repository, source, root, pin, mut image) = verified_pinned_sdk_fixture()?;
    let cancel = CancellationToken::new();
    let home = image.home().to_path_buf();
    let expected_home = root
        .join("minecraft-toolchain")
        .join("jbrsdk")
        .join("installs")
        .join("JetBrains-jbrsdk-17.0.14-windows-x64-b1367.22");
    assert_eq!(home, expected_home);
    assert_eq!(
        NativeCacheRoot::preflight_for_verified_pinned_sdk(
            &root,
            &repository,
            &source,
            &mut image,
            &pin,
            &pin.artifacts[0],
        )?,
        root
    );
    // The ordinary explicit-SDK route still rejects this overlapping home.
    drop(NativeCacheRoot::preflight(&root, &repository, &source, &home).unwrap_err());
    drop(NativeCacheRoot::acquire(&root, &repository, &source, &home, &cancel).unwrap_err());
    let owner = NativeCacheRoot::acquire_for_verified_pinned_sdk(
        &root,
        &repository,
        &source,
        image,
        &pin,
        &pin.artifacts[0],
        &cancel,
    )?;
    assert_eq!(owner.path(), root);
    owner.recheck_verified_pinned_sdk(&cancel)?;
    drop(owner);
    Ok(())
}

#[cfg(windows)]
#[test]
fn native_cache_verified_pinned_sdk_rejects_wrong_root_and_pin_before_claim() -> Result<()> {
    let (_temporary, repository, source, root, pin, image) = verified_pinned_sdk_fixture()?;
    let other = root.parent().unwrap().join("other-native-cache");
    drop(
        NativeCacheRoot::acquire_for_verified_pinned_sdk(
            &other,
            &repository,
            &source,
            image,
            &pin,
            &pin.artifacts[0],
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert!(!other.exists());

    let (_temporary, repository, source, root, pin, image) = verified_pinned_sdk_fixture()?;
    let mut wrong_pin = pin.clone();
    wrong_pin.build = "b1367.23".to_owned();
    drop(
        NativeCacheRoot::acquire_for_verified_pinned_sdk(
            &root,
            &repository,
            &source,
            image,
            &wrong_pin,
            &pin.artifacts[0],
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn native_cache_verified_pinned_sdk_rejects_tampered_image_and_marker() -> Result<()> {
    let (_temporary, repository, source, root, pin, mut image) = verified_pinned_sdk_fixture()?;
    assert!(fs::write(image.home().join("lib/modules"), b"tampered modules").is_err());
    NativeCacheRoot::preflight_for_verified_pinned_sdk(
        &root,
        &repository,
        &source,
        &mut image,
        &pin,
        &pin.artifacts[0],
    )?;

    let (_temporary, repository, source, root, pin, mut image) = verified_pinned_sdk_fixture()?;
    fs::write(root.join(MARKER), b"wrong owner")?;
    drop(
        NativeCacheRoot::preflight_for_verified_pinned_sdk(
            &root,
            &repository,
            &source,
            &mut image,
            &pin,
            &pin.artifacts[0],
        )
        .unwrap_err(),
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn native_cache_verified_pinned_sdk_never_adopts_an_unmarked_cold_root() -> Result<()> {
    let (_temporary, repository, source, root, pin, mut image) = verified_pinned_sdk_fixture()?;
    fs::remove_file(root.join(MARKER))?;
    drop(
        NativeCacheRoot::preflight_for_verified_pinned_sdk(
            &root,
            &repository,
            &source,
            &mut image,
            &pin,
            &pin.artifacts[0],
        )
        .unwrap_err(),
    );
    drop(
        NativeCacheRoot::acquire_for_verified_pinned_sdk(
            &root,
            &repository,
            &source,
            image,
            &pin,
            &pin.artifacts[0],
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert!(!root.join(MARKER).exists());
    Ok(())
}

#[test]
fn native_cache_preflight_has_no_effects_and_allows_future_source_project() -> Result<()> {
    let (_temporary, repository, _, java) = fixture()?;
    let source = repository.join("not-generated/nested-projection");
    let cache = cache_path(&repository);
    assert_eq!(
        NativeCacheRoot::preflight(&cache, &repository, &source, &java)?,
        cache
    );
    assert!(!cache.exists());
    assert!(!repository.join("not-generated").exists());
    Ok(())
}

#[test]
fn native_cache_rejects_unsafe_spelling_before_any_creation() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let parent = repository.parent().unwrap();
    for selected in [
        PathBuf::from("relative-native-cache"),
        parent.join("missing-parent/cache"),
        parent.join("./native-cache"),
        parent.join("child/../native-cache"),
        parent.join("native-cache."),
        parent.join("native-cache "),
        parent.join("native\ncache"),
        parent.join("NUL"),
        parent.join("con.txt"),
        parent.join("COM1.data"),
        parent.join("LPT²"),
        parent.join("cache:alternate"),
    ] {
        drop(NativeCacheRoot::preflight(&selected, &repository, &source, &java).unwrap_err());
        drop(
            NativeCacheRoot::acquire(
                &selected,
                &repository,
                &source,
                &java,
                &CancellationToken::new(),
            )
            .unwrap_err(),
        );
    }
    assert!(!parent.join("native-cache").exists());
    assert!(!parent.join("missing-parent").exists());
    assert!(!parent.join("child").exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn native_cache_rejects_filesystem_root_verbatim_and_device_aliases() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    for selected in [
        repository.ancestors().last().unwrap().to_owned(),
        PathBuf::from(format!(r"\\?\{}", cache.display())),
        PathBuf::from(r"\\.\C:\native-cache"),
    ] {
        drop(NativeCacheRoot::preflight(&selected, &repository, &source, &java).unwrap_err());
    }
    assert!(!cache.exists());
    Ok(())
}

#[test]
fn native_cache_rejects_repository_ancestor_and_project_sdk_overlap() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    for selected in [
        repository.clone(),
        repository.parent().unwrap().to_owned(),
        source.clone(),
        source.join("child"),
        java.clone(),
        java.join("child"),
    ] {
        drop(NativeCacheRoot::preflight(&selected, &repository, &source, &java).unwrap_err());
        assert!(!selected.join(MARKER).exists());
    }
    let future_source = repository.join("future/projection");
    let future_parent = repository.join("future");
    drop(
        NativeCacheRoot::preflight(&future_parent, &repository, &future_source, &java).unwrap_err(),
    );
    assert!(!future_parent.exists());
    // A separate derived directory under the repository remains a valid choice.
    let sibling = repository.join("separate-derived-cache");
    assert_eq!(
        NativeCacheRoot::preflight(&sibling, &repository, &source, &java)?,
        sibling
    );
    Ok(())
}

#[test]
fn native_cache_never_claims_an_existing_unmarked_user_directory() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    fs::create_dir(&cache)?;
    fs::write(
        cache.join("user-evidence.bin"),
        b"preserved arbitrary user bytes",
    )?;
    drop(NativeCacheRoot::preflight(&cache, &repository, &source, &java).unwrap_err());
    let started = Instant::now();
    drop(
        NativeCacheRoot::acquire(
            &cache,
            &repository,
            &source,
            &java,
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(
        fs::read(cache.join("user-evidence.bin"))?,
        b"preserved arbitrary user bytes"
    );
    assert!(!cache.join(MARKER).exists());
    assert_eq!(fs::read_dir(&cache)?.count(), 1);
    Ok(())
}

#[test]
fn native_cache_new_marker_is_exact_and_an_owned_root_can_be_reused() -> Result<()> {
    let (temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    let first = NativeCacheRoot::acquire(
        &cache,
        &repository,
        &source,
        &java,
        &CancellationToken::new(),
    )?;
    assert_eq!(first.path(), cache);
    assert_eq!(fs::read(cache.join(MARKER))?, marker_bytes(&cache)?);
    let second = NativeCacheRoot::acquire(
        &cache,
        &repository,
        &source,
        &java,
        &CancellationToken::new(),
    )?;
    assert_eq!(
        NativeCacheRoot::preflight(&cache, &repository, &source, &java)?,
        cache
    );
    assert_eq!(second.path(), first.path());
    #[cfg(windows)]
    OpenOptions::new()
        .write(true)
        .open(cache.join(MARKER))
        .unwrap_err();
    drop(second);
    drop(first);
    drop(temporary);
    Ok(())
}

#[test]
fn native_cache_wrong_root_or_noncanonical_marker_is_not_repaired() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    fs::create_dir(&cache)?;
    let wrong = facet_json::to_string(&(SCHEMA.to_owned(), "some-other-root".to_owned()))?;
    fs::write(cache.join(MARKER), &wrong)?;
    drop(
        NativeCacheRoot::acquire(
            &cache,
            &repository,
            &source,
            &java,
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert_eq!(fs::read(cache.join(MARKER))?, wrong.as_bytes());
    let mut noncanonical = marker_bytes(&cache)?;
    noncanonical.push(b'\n');
    fs::write(cache.join(MARKER), &noncanonical)?;
    drop(NativeCacheRoot::preflight(&cache, &repository, &source, &java).unwrap_err());
    assert_eq!(fs::read(cache.join(MARKER))?, noncanonical);
    Ok(())
}

#[test]
fn native_cache_hardlinked_marker_is_refused_without_removing_evidence() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    fs::create_dir(&cache)?;
    let outside = repository.parent().unwrap().join("ownership-evidence.json");
    let raw = marker_bytes(&cache)?;
    fs::write(&outside, &raw)?;
    fs::hard_link(&outside, cache.join(MARKER))?;
    drop(NativeCacheRoot::preflight(&cache, &repository, &source, &java).unwrap_err());
    drop(
        NativeCacheRoot::acquire(
            &cache,
            &repository,
            &source,
            &java,
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert_eq!(fs::read(&outside)?, raw);
    assert!(cache.join(MARKER).exists());
    Ok(())
}

#[test]
fn native_cache_prepares_only_contained_normal_descendants() -> Result<()> {
    let (temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    let owner = NativeCacheRoot::acquire(
        &cache,
        &repository,
        &source,
        &java,
        &CancellationToken::new(),
    )?;
    let projection_key = "a".repeat(64);
    for relative in [
        format!("projects/{projection_key}"),
        "nfrt".to_owned(),
        "local-dependencies-v1".to_owned(),
    ] {
        let prepared = owner.prepare_directory(&relative, &CancellationToken::new())?;
        assert_eq!(prepared, cache.join(relative));
        assert!(prepared.is_dir());
    }
    for relative in [
        "",
        "../escape",
        "one/../escape",
        "/absolute",
        "a\\b",
        "a//b",
        "a/./b",
        "NUL/child",
        "a/child.",
    ] {
        drop(
            owner
                .prepare_directory(relative, &CancellationToken::new())
                .unwrap_err(),
        );
    }
    assert!(!cache.join("a").exists());
    assert!(!cache.parent().unwrap().join("escape").exists());
    drop(owner);
    drop(temporary);
    Ok(())
}

#[test]
fn active_native_root_leases_nested_artifact_parents_without_retaining_them() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    let owner = NativeCacheRoot::acquire(
        &cache,
        &repository,
        &source,
        &java,
        &CancellationToken::new(),
    )?;
    assert_eq!(owner.path(), cache);
    let artifact = cache.join("minecraft-toolchain/maven/org/example/fixture.jar");
    let guards = NativeCacheRoot::guard_artifact_parent_if_owned(
        Some(&owner),
        &artifact,
        &CancellationToken::new(),
    )?;
    #[cfg(windows)]
    assert_eq!(
        guards.len(),
        artifact
            .parent()
            .expect("artifact parent")
            .ancestors()
            .count()
            + 1,
        "one lease per directory and one retained ownership marker",
    );
    assert!(artifact.parent().expect("artifact parent").is_dir());
    assert!(!artifact.exists());
    let temporary_artifact = artifact.with_extension("jar.tmp");
    fs::write(&temporary_artifact, b"frozen bytes")?;
    fs::rename(&temporary_artifact, &artifact)?;
    assert_eq!(fs::read(&artifact)?, b"frozen bytes");
    drop(guards);

    owner.prepare_directory(
        "minecraft-toolchain/minecraft/versions",
        &CancellationToken::new(),
    )?;
    let client = cache.join("minecraft-toolchain/minecraft/versions/1.19.2/client.jar");
    let client_guards = NativeCacheRoot::guard_artifact_parent_if_owned(
        Some(&owner),
        &client,
        &CancellationToken::new(),
    )?;
    let temporary_client = client.with_extension("jar.tmp");
    fs::write(&temporary_client, b"verified client bytes")?;
    fs::rename(&temporary_client, &client)?;
    assert_eq!(fs::read(&client)?, b"verified client bytes");
    drop(client_guards);

    let blocked = cache.join("minecraft-toolchain/maven/org/blocked");
    fs::write(&blocked, b"unrelated user file")?;
    drop(
        NativeCacheRoot::guard_artifact_parent_if_owned(
            Some(&owner),
            &blocked.join("fixture.jar"),
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert_eq!(fs::read(&blocked)?, b"unrelated user file");
    let project = owner.prepare_directory("projects/fixture-key", &CancellationToken::new())?;
    let lock_parent = project.join(".locks");
    fs::write(&lock_parent, b"preexisting user bytes")?;
    drop(
        owner
            .guard_artifact_parent(
                &lock_parent.join("build-cache.lock"),
                &CancellationToken::new(),
            )
            .unwrap_err(),
    );
    assert_eq!(fs::read(&lock_parent)?, b"preexisting user bytes");
    drop(
        NativeCacheRoot::guard_artifact_parent_if_owned(
            Some(&owner),
            &cache.join("minecraft-toolchain/../escape.jar"),
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    assert!(!cache.join("escape.jar").exists());

    // An independent legacy invocation has no access to this invocation’s lease.
    assert!(
        NativeCacheRoot::guard_artifact_parent_if_owned(
            None,
            &artifact,
            &CancellationToken::new()
        )?
        .is_empty()
    );
    let legacy = repository.join("legacy/fixture.jar");
    assert!(
        NativeCacheRoot::guard_artifact_parent_if_owned(
            Some(&owner),
            &legacy,
            &CancellationToken::new(),
        )?
        .is_empty()
    );
    assert!(!legacy.parent().expect("legacy parent").exists());
    Ok(())
}

#[test]
fn native_cache_cancellation_preserves_unclaimed_and_claimed_roots() -> Result<()> {
    let (temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    let cancelled = CancellationToken::new();
    cancelled.request_cancel("native-root fixture cancellation");
    drop(NativeCacheRoot::acquire(&cache, &repository, &source, &java, &cancelled).unwrap_err());
    assert!(!cache.exists());
    let owner = NativeCacheRoot::acquire(
        &cache,
        &repository,
        &source,
        &java,
        &CancellationToken::new(),
    )?;
    let raw = fs::read(cache.join(MARKER))?;
    drop(
        owner
            .prepare_directory("must-not-appear", &cancelled)
            .unwrap_err(),
    );
    assert!(!cache.join("must-not-appear").exists());
    assert_eq!(fs::read(cache.join(MARKER))?, raw);
    drop(owner);
    drop(temporary);
    Ok(())
}

#[test]
fn native_cache_wait_for_parallel_claim_is_read_only_and_cancellable() -> Result<()> {
    let (_temporary, repository, _, _) = fixture()?;
    let cache = cache_path(&repository);
    fs::create_dir(&cache)?;
    let cancelled = CancellationToken::new();
    cancelled.request_cancel("cancel ownership marker wait");
    drop(wait_for_marker(&cache, &cancelled).unwrap_err());
    assert_eq!(fs::read_dir(&cache)?.count(), 0);
    Ok(())
}

#[test]
fn native_cache_parallel_new_root_claims_share_the_same_marker() -> Result<()> {
    let (temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    let barrier = Arc::new(Barrier::new(2));
    let (first, second) = thread::scope(|scope| {
        let inputs = (&cache, &repository, &source, &java);
        let first_barrier = Arc::clone(&barrier);
        let first = scope.spawn(move || {
            first_barrier.wait();
            NativeCacheRoot::acquire(
                inputs.0,
                inputs.1,
                inputs.2,
                inputs.3,
                &CancellationToken::new(),
            )
        });
        let second = scope.spawn(move || {
            barrier.wait();
            NativeCacheRoot::acquire(
                inputs.0,
                inputs.1,
                inputs.2,
                inputs.3,
                &CancellationToken::new(),
            )
        });
        (
            first.join().expect("first root claimant panicked"),
            second.join().expect("second root claimant panicked"),
        )
    });
    let first = first?;
    let second = second?;
    assert_eq!(first.path(), second.path());
    assert_eq!(fs::read(cache.join(MARKER))?, marker_bytes(&cache)?);
    drop(first);
    drop(second);
    drop(temporary);
    Ok(())
}

#[test]
fn native_cache_preflight_waits_read_only_for_a_parallel_marker_commit() -> Result<()> {
    let (temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    fs::create_dir(&cache)?;
    let result = thread::scope(|scope| {
        let publishing = scope.spawn(|| {
            thread::sleep(Duration::from_millis(25));
            write_marker(&cache)
        });
        let checked = NativeCacheRoot::preflight(&cache, &repository, &source, &java);
        publishing.join().expect("marker publisher panicked")?;
        checked
    })?;
    assert_eq!(result, cache);
    assert_eq!(fs::read_dir(&cache)?.count(), 1);
    assert_eq!(fs::read(cache.join(MARKER))?, marker_bytes(&cache)?);
    drop(temporary);
    Ok(())
}

#[cfg(windows)]
#[test]
fn native_cache_rejects_junction_roots_and_owned_descendant_aliases() -> Result<()> {
    use std::os::windows::process::CommandExt as _;
    let (temporary, repository, source, java) = fixture()?;
    let cache = cache_path(&repository);
    let target = repository.parent().unwrap().join("outside-junction-target");
    fs::create_dir(&target)?;
    fs::write(target.join("sentinel.bin"), b"preserved outside target")?;
    let owner = NativeCacheRoot::acquire(
        &cache,
        &repository,
        &source,
        &java,
        &CancellationToken::new(),
    )?;
    let junction = cache.join("linked");
    let output = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&junction)
        .arg(&target)
        .creation_flags(0x0800_0000)
        .output()?;
    ensure!(
        output.status.success(),
        "Temporary junction fixture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    drop(NativeCacheRoot::preflight(&junction, &repository, &source, &java).unwrap_err());
    drop(
        NativeCacheRoot::preflight(&junction.join("new-root"), &repository, &source, &java)
            .unwrap_err(),
    );
    drop(
        owner
            .prepare_directory("linked/child", &CancellationToken::new())
            .unwrap_err(),
    );
    assert_eq!(
        fs::read(target.join("sentinel.bin"))?,
        b"preserved outside target"
    );
    assert!(!target.join("child").exists());
    assert!(!target.join("new-root").exists());
    drop(owner);
    drop(temporary);
    Ok(())
}

#[cfg(unix)]
#[test]
fn native_cache_rejects_symlink_roots_without_creating_the_target_child() -> Result<()> {
    let (_temporary, repository, source, java) = fixture()?;
    let target = repository.parent().unwrap().join("outside-link-target");
    fs::create_dir(&target)?;
    let alias = repository.parent().unwrap().join("cache-alias");
    std::os::unix::fs::symlink(&target, &alias)?;
    assert!(NativeCacheRoot::preflight(&alias, &repository, &source, &java).is_err());
    assert!(NativeCacheRoot::preflight(&alias.join("child"), &repository, &source, &java).is_err());
    assert!(!target.join("child").exists());
    Ok(())
}

#[test]
fn derived_root_none_preserves_the_complete_legacy_build_plan_wire() -> Result<()> {
    let plan = super::super::tests::minimal_plan_for_paths();
    assert!(plan.derived_cache_root.is_none());
    let raw = facet_json::to_string_pretty(&plan)?;
    assert_eq!(raw.len(), 4279);
    assert_eq!(
        sha256(raw.as_bytes()),
        "sha256:14106f776a5ca86f609d735fea05e3d2c4236136957d711ad9cf93c95a0a1f33"
    );
    assert!(!raw.contains("\"derived_cache_root\""));
    Ok(())
}

#[test]
fn derived_root_some_adds_one_path_string_without_changing_other_wire_bytes() -> Result<()> {
    let mut plan = super::super::tests::minimal_plan_for_paths();
    let baseline = facet_json::to_string(&plan)?;
    plan.derived_cache_root = Some(PathBuf::from("C:/sfm-derived-fixture"));
    let mut with_root = facet_json::to_string(&plan)?;
    assert_eq!(with_root.matches("\"derived_cache_root\":").count(), 1);
    let fragment = format!(
        "\"derived_cache_root\":{}",
        facet_json::to_string(&"C:/sfm-derived-fixture")?
    );
    let start = with_root
        .find(&fragment)
        .expect("path property must use JsonOptionalPath string wire");
    let end = start + fragment.len();
    if with_root.as_bytes().get(end) == Some(&b',') {
        with_root.replace_range(start..=end, "");
    } else {
        assert_eq!(with_root.as_bytes().get(start - 1), Some(&b','));
        with_root.replace_range(start - 1..end, "");
    }
    assert_eq!(with_root, baseline);
    Ok(())
}

#[test]
fn native_cache_cli_preflight_accepts_trusted_canonical_inputs_before_source_generation()
-> Result<()> {
    let (_temporary, repository, _, java) = fixture()?;
    let cache = cache_path(&repository);
    // CoreCatalog and SDK admission use std canonical paths (verbatim on
    // Windows). They are trusted inputs, unlike the explicit output spelling.
    let repository = fs::canonicalize(repository)?;
    let java = fs::canonicalize(java)?;
    let source = repository.join("not-generated/projection");
    assert_eq!(
        super::super::preflight_named_cache_root(&cache, &repository, &source, &java)?,
        cache
    );
    assert!(!cache.exists());
    assert!(!source.exists());
    Ok(())
}

#[test]
fn native_cache_catalog_style_source_paths_cover_existing_and_missing_ancestors() -> Result<()> {
    let (_temporary, repository, _, java) = fixture()?;
    let cache = cache_path(&repository);
    let existing = repository.join("catalog/existing/projection");
    fs::create_dir_all(&existing)?;
    for relative in [
        "catalog/existing/projection",
        "catalog/existing/new-projection",
        "not-generated/nested/projection",
    ] {
        let source = repository.join(relative);
        assert_eq!(
            NativeCacheRoot::preflight(&cache, &repository, &source, &java)?,
            cache
        );
        assert_eq!(
            super::super::preflight_named_cache_root(&cache, &repository, &source, &java)?,
            cache
        );
        let canonical_repository = fs::canonicalize(&repository)?;
        let canonical_java = fs::canonicalize(&java)?;
        let canonical_source = canonical_repository.join(relative);
        assert_eq!(
            super::super::preflight_named_cache_root(
                &cache,
                &canonical_repository,
                &canonical_source,
                &canonical_java,
            )?,
            cache
        );
    }
    assert!(!cache.exists());
    assert!(!repository.join("catalog/existing/new-projection").exists());
    assert!(!repository.join("not-generated").exists());
    assert!(existing.is_dir());
    Ok(())
}

#[test]
fn native_cache_normalized_future_source_keeps_traversal_and_overlap_rejections() -> Result<()> {
    let (_temporary, repository, _, java) = fixture()?;
    let cache = cache_path(&repository);
    let source = repository.join("not-generated/nested/projection");
    for output in [repository.join("not-generated"), source.clone()] {
        drop(NativeCacheRoot::preflight(&output, &repository, &source, &java).unwrap_err());
        assert!(!output.exists());
    }
    for relative in ["not-generated/../projection", "not-generated/./projection"] {
        drop(
            NativeCacheRoot::preflight(&cache, &repository, &repository.join(relative), &java)
                .unwrap_err(),
        );
    }
    assert!(!cache.exists());
    assert!(!repository.join("not-generated").exists());
    Ok(())
}

#[test]
fn concurrent_same_version_projections_adopt_cli_cache_root_marker() -> Result<()> {
    let (_temporary, repository, _, _) = fixture()?;
    let proj_a = repository.join("platform/minecraft/projections/sfm-4.35.0/mc-1.19.2");
    let proj_b = repository.join("platform/minecraft/projections/sfm-dev/mc-1.19.2");
    fs::create_dir_all(&proj_a)?;
    fs::create_dir_all(&proj_b)?;

    let shared = repository.parent().unwrap().join("shared-user-cache");
    fs::create_dir(&shared)?;
    fs::write(shared.join(CACHE_ROOT_MARKER), CACHE_ROOT_MARKER_CONTENT)?;

    let barrier = Arc::new(Barrier::new(4));
    let mut handles = Vec::new();
    for index in 0..4 {
        let barrier = Arc::clone(&barrier);
        let shared = shared.clone();
        let repository = repository.clone();
        let project = if index % 2 == 0 {
            proj_a.clone()
        } else {
            proj_b.clone()
        };
        handles.push(thread::spawn(move || -> Result<PathBuf> {
            barrier.wait();
            let owner = NativeCacheRoot::acquire_for_source(
                &shared,
                &repository,
                &project,
                &CancellationToken::new(),
            )?;
            Ok(owner.path().to_path_buf())
        }));
    }
    for handle in handles {
        let owned = handle.join().expect("adoption thread panicked")?;
        assert_eq!(owned, shared);
    }
    assert!(shared.join(MARKER).is_file());

    // Arbitrary unmarked existing directories are still rejected.
    let unmarked = repository.parent().unwrap().join("arbitrary-unmarked");
    fs::create_dir(&unmarked)?;
    fs::write(unmarked.join("notes.txt"), b"user data")?;
    drop(
        NativeCacheRoot::acquire_for_source(
            &unmarked,
            &repository,
            &proj_a,
            &CancellationToken::new(),
        )
        .unwrap_err(),
    );
    Ok(())
}
