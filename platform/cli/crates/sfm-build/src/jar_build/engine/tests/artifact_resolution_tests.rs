use super::fixtures::TestDir;
use super::fixtures::git_stdout_test;
use super::fixtures::run_git;
use super::fixtures::serve_http_bodies;
use super::fixtures::test_cancellation_token;
use crate::artifact_lock::ArtifactLock;
use crate::git_fixture;
use crate::jar_build::engine;
use crate::jar_build::engine::ArtifactId;
use crate::jar_build::engine::ArtifactLockEntry;
use crate::jar_build::engine::ArtifactLockfile;
use crate::jar_build::engine::ArtifactPurpose;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::Repository;
use crate::jar_build::engine::Resolver;
use crate::jar_build::engine::SourceBuildProvenance;
use crate::jar_build::engine::SourceBuildSystem;
use crate::jar_build::engine::artifact_lock_path;
use crate::jar_build::engine::copy_file_to_path_checked;
use crate::jar_build::engine::download_to_path_overwrite_with_expected_hash;
use crate::jar_build::engine::prepare_existing_artifact_for_reuse;
use crate::jar_build::engine::replace_artifact_file;
use crate::jar_build::engine::write_unique_temp_file;
use crate::toolchain_lockfile_schema;
use reqwest::blocking::Client;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[test]
fn prepare_existing_artifact_quarantines_wrong_sha1() {
    let test_dir = TestDir::new("prepare-existing-artifact");
    let artifact = test_dir.path.join("artifact.jar");
    fs::write(&artifact, b"bad").expect("artifact should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    prepare_existing_artifact_for_reuse(&artifact, Some(&expected_hash))
        .expect("corrupt artifact should be quarantined");

    assert!(!artifact.exists());
    let bad_entries = matching_siblings(&artifact, "bad");
    assert_eq!(bad_entries.len(), 1);
    assert_eq!(
        fs::read(&bad_entries[0]).expect("bad artifact should remain readable"),
        b"bad"
    );
}

#[test]
fn copy_file_to_path_checked_skips_existing_valid_artifact() {
    let test_dir = TestDir::new("copy-file-skips-existing-valid");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"bad").expect("source should be written");
    fs::write(&destination, b"good").expect("destination should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    copy_file_to_path_checked(&source, &destination, Some(&expected_hash))
        .expect("valid destination should skip copying the bad source");

    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(
        ContentHash::from_path(&destination, ContentHashAlgorithm::Blake3)
            .expect("destination should hash"),
        expected_hash
    );
    assert_eq!(matching_siblings(&destination, "tmp").len(), 0);
}

#[test]
fn copy_file_to_path_checked_waits_and_reuses_artifact_created_by_lock_holder() {
    let test_dir = TestDir::new("copy-file-waits-for-valid-final");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"bad").expect("source should be written");
    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    let lock_path = artifact_lock_path(&destination).expect("artifact should have lock path");
    let lock =
        ArtifactLock::acquire(&lock_path, destination.display().to_string()).expect("first lock");

    let thread_source = source.clone();
    let thread_destination = destination.clone();
    let thread_expected_hash = expected_hash;
    let started = Instant::now();
    let waiter = thread::spawn(move || {
        copy_file_to_path_checked(
            &thread_source,
            &thread_destination,
            Some(&thread_expected_hash),
        )
    });

    thread::sleep(Duration::from_millis(50));
    fs::write(&destination, b"good").expect("lock holder should write final artifact");
    drop(lock);
    waiter
        .join()
        .expect("waiter thread should finish")
        .expect("waiter should reuse valid final artifact");

    assert!(started.elapsed() >= Duration::from_millis(40));
    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(
        ContentHash::from_path(&destination, ContentHashAlgorithm::Blake3)
            .expect("destination should hash"),
        expected_hash
    );
    assert_eq!(matching_siblings(&destination, "tmp").len(), 0);
}

#[test]
fn resolver_cache_hit_waits_for_writer_lock_before_reading() {
    let test_dir = TestDir::new("resolver-cache-hit-waits-for-writer");
    let coordinate =
        MavenCoordinate::parse("example.group:artifact:1.0.0").expect("coordinate should parse");
    let resolver = Resolver::new(
        test_dir.path.join("maven"),
        Vec::new(),
        false,
        false,
        Vec::new(),
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let cache_path = resolver.cache_path_for(&coordinate);
    fs::create_dir_all(cache_path.parent().expect("cache path should have parent"))
        .expect("cache parent should be created");
    fs::write(&cache_path, b"cached").expect("cached artifact should be written");
    let lock_path = artifact_lock_path(&cache_path).expect("artifact should have lock path");
    let writer_lock =
        ArtifactLock::acquire(&lock_path, cache_path.display().to_string()).expect("writer lock");

    let started = Instant::now();
    let waiter = thread::spawn(move || {
        resolver.resolve_artifact(
            ArtifactId::from("cached-artifact"),
            &coordinate,
            ArtifactPurpose::from("resolver test"),
        )
    });

    thread::sleep(Duration::from_millis(50));
    drop(writer_lock);
    let artifact = waiter
        .join()
        .expect("resolver thread should finish")
        .expect("cached artifact should resolve");

    assert!(started.elapsed() >= Duration::from_millis(40));
    assert_eq!(artifact.cache_path, cache_path);
    assert_eq!(
        artifact.content_hash,
        Some(ContentHash::from_bytes(
            b"cached",
            ContentHashAlgorithm::Blake3
        ))
    );
}

#[test]
fn resolver_reuses_validated_cursemaven_cache_offline() {
    let test_dir = TestDir::new("resolver-cursemaven-offline-cache");
    let coordinate = MavenCoordinate::parse("curse.maven:mekanism-268560:4644795")
        .expect("CurseMaven coordinate should parse");
    let bytes = b"validated CurseMaven artifact";
    let hash = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Blake3);
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_owned(),
        maven_cache_dir: PathBuf::from("$sfm-cache/maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "cursemaven".to_owned(),
            url: "http://127.0.0.1:1".to_owned(),
        }],
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("cursemaven".to_owned()),
            url: Some(
                "https://www.cursemaven.com/curse/maven/mekanism-268560/4644795/mekanism-268560-4644795.jar"
                    .to_owned(),
            ),
            cache_path: PathBuf::from(
                "$sfm-cache/maven/curse/maven/mekanism-268560/4644795/mekanism-268560-4644795.jar",
            ),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash,
            weak: None,
        }],
    };
    let resolver = Resolver::new(
        test_dir.path.join("maven"),
        lockfile.repositories.clone(),
        false,
        false,
        Vec::new(),
        Some(lockfile),
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let cache_path = resolver.cache_path_for(&coordinate);
    fs::create_dir_all(cache_path.parent().expect("cache parent should exist"))
        .expect("cache parent should be created");
    fs::write(&cache_path, bytes).expect("validated cache artifact should be written");

    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("mekanism-main"),
            &coordinate,
            ArtifactPurpose::from("runtime"),
        )
        .expect("valid cache should resolve without contacting the unavailable repository");

    assert!(!artifact.downloaded);
    assert_eq!(artifact.provenance.source, ArtifactSource::RemoteMaven);
    assert_eq!(artifact.repository.as_deref(), Some("cursemaven"));
    assert_eq!(artifact.content_hash, Some(hash));
}

#[test]
fn resolver_refreshes_cursemaven_from_locked_url_before_repository_candidates() {
    let test_dir = TestDir::new("resolver-cursemaven-locked-direct-url");
    let coordinate = MavenCoordinate::parse("curse.maven:jade-324717:8068368")
        .expect("CurseMaven coordinate should parse");
    let bytes = b"locked direct CurseForge artifact";
    let hash = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Blake3);
    let (url, server) = serve_http_bodies(vec![bytes.to_vec()]);
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "26.1.2".to_owned(),
        maven_cache_dir: PathBuf::from("$sfm-cache/maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "CurseMaven".to_owned(),
            url: "http://127.0.0.1:1".to_owned(),
        }],
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::RemoteMaven,
            repository: Some("CurseMaven".to_owned()),
            url: Some(url.clone()),
            cache_path: PathBuf::from(
                "$sfm-cache/maven/curse/maven/jade-324717/8068368/jade-324717-8068368.jar",
            ),
            original_path: None,
            source_relative_path: None,
            source_git: None,
            source_build: None,
            hash,
            weak: None,
        }],
    };
    let resolver = Resolver::new(
        test_dir.path.join("maven"),
        lockfile.repositories.clone(),
        true,
        false,
        Vec::new(),
        None,
        Some(lockfile),
        test_cancellation_token(),
    )
    .expect("resolver should build");

    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("jade-main"),
            &coordinate,
            ArtifactPurpose::from("runtime"),
        )
        .expect("locked URL should refresh without contacting the unavailable repository");
    server.join().expect("test server should finish");

    assert!(artifact.downloaded);
    assert_eq!(
        fs::read(&artifact.cache_path).expect("artifact should read"),
        bytes
    );
    assert_eq!(artifact.provenance.source, ArtifactSource::RemoteMaven);
    assert_eq!(artifact.repository.as_deref(), Some("CurseMaven"));
    assert_eq!(artifact.url.as_deref(), Some(url.as_str()));
    assert_eq!(artifact.content_hash, Some(hash));
}

#[test]
fn resolver_imports_from_explicit_project_artifact_source() {
    let test_dir = TestDir::new("resolver-explicit-artifact-source");
    let source_root = test_dir.path.join("source-project");
    let libs_dir = source_root.join("build").join("libs");
    fs::create_dir_all(&libs_dir).expect("source build libs should be created");
    let coordinate = MavenCoordinate::parse("example.group:artifact:1.0.0:sources")
        .expect("classifier coordinate should parse");
    let source_artifact = libs_dir.join(coordinate.file_name());
    fs::write(&source_artifact, b"explicit source").expect("source artifact should be written");
    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(
        &source_root,
        [
            "remote",
            "add",
            "origin",
            "https://example.test/sfm/source-project.git",
        ],
    );
    run_git(&source_root, ["add", "."]);
    git_fixture::commit(&source_root, "initial artifact");

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        Vec::new(),
        false,
        false,
        vec![source_root],
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("explicit-source"),
            &coordinate,
            ArtifactPurpose::from("explicit source test"),
        )
        .expect("artifact should import from explicit source");

    assert_eq!(
        fs::read(&artifact.cache_path).expect("cache artifact should be readable"),
        b"explicit source"
    );
    assert_eq!(artifact.provenance.source, ArtifactSource::ExplicitSource);
    assert_eq!(
        artifact.provenance.original_path.as_deref(),
        Some(source_artifact.as_path())
    );
    let expected_source_relative_path =
        Path::new("build").join("libs").join(coordinate.file_name());
    assert_eq!(
        artifact.provenance.source_relative_path.as_deref(),
        Some(expected_source_relative_path.as_path())
    );
    assert_eq!(
        artifact
            .provenance
            .source_git
            .as_ref()
            .and_then(|source_git| source_git.remote_url.as_deref()),
        Some("https://example.test/sfm/source-project.git")
    );
    assert_eq!(
        artifact.repository.as_deref(),
        Some("explicit-artifact-source")
    );
}

#[test]
fn resolver_prefers_explicit_artifact_source_over_locked_source_build() {
    let test_dir = TestDir::new("resolver-explicit-source-priority");
    let source_root = test_dir.path.join("source-project");
    let libs_dir = source_root.join("build").join("libs");
    fs::create_dir_all(&libs_dir).expect("source build libs should be created");
    let coordinate =
        MavenCoordinate::parse("example.group:artifact:1.0.0").expect("coordinate should parse");
    let source_artifact = libs_dir.join(coordinate.file_name());
    fs::write(&source_artifact, b"explicit source")
        .expect("explicit source artifact should be written");
    run_git(&source_root, ["init"]);
    run_git(&source_root, ["config", "user.name", "SFM Test"]);
    run_git(
        &source_root,
        ["config", "user.email", "sfm-test@example.test"],
    );
    run_git(&source_root, ["add", "."]);
    git_fixture::commit(&source_root, "explicit source artifact");
    let commit = git_stdout_test(&source_root, ["rev-parse", "HEAD"]);
    let source_build = SourceBuildProvenance {
        build_system: SourceBuildSystem::GradleWrapper,
        tasks: vec!["jar".to_string()],
        environment: BTreeMap::new(),
        output_path: Path::new("build").join("libs").join(coordinate.file_name()),
    };
    let hash = ContentHash::from_bytes(b"explicit source", ContentHashAlgorithm::Blake3);
    let lockfile = ArtifactLockfile {
        neoform: None,
        schema_version: toolchain_lockfile_schema::ENGINE_SCHEMA_VERSION,
        minecraft_version: "1.19.2".to_string(),
        maven_cache_dir: PathBuf::from("$sfm-cache").join("maven"),
        allow_local_artifact_cache: false,
        repositories: vec![Repository {
            name: "maven-central".to_string(),
            url: "http://127.0.0.1:1".to_string(),
        }],
        dependencies: Vec::new(),
        artifacts: vec![ArtifactLockEntry {
            coordinate: Some(coordinate.to_string()),
            source: ArtifactSource::SourceBuild,
            repository: Some("source-build".to_string()),
            url: None,
            cache_path: PathBuf::from("$sfm-cache")
                .join("maven/example/group/artifact/1.0.0/artifact-1.0.0.jar"),
            original_path: None,
            source_relative_path: Some(source_build.output_path.clone()),
            source_git: Some(engine::SourceGitProvenance {
                root: source_root.clone(),
                commit,
                branch: "main".to_string(),
                dirty: false,
                remote_url: None,
            }),
            source_build: Some(source_build),
            hash,
            weak: None,
        }],
    };

    let resolver = Resolver::new(
        test_dir.path.join("maven-cache"),
        lockfile.repositories.clone(),
        false,
        false,
        vec![source_root.clone()],
        None,
        Some(lockfile),
        test_cancellation_token(),
    )
    .expect("resolver should build");
    let artifact = resolver
        .resolve_artifact(
            ArtifactId::from("explicit-source-priority"),
            &coordinate,
            ArtifactPurpose::from("explicit source priority test"),
        )
        .expect("explicit artifact source should take priority");

    assert_eq!(artifact.provenance.source, ArtifactSource::ExplicitSource);
    assert_eq!(
        fs::read(&artifact.cache_path).expect("cached artifact should be readable"),
        b"explicit source"
    );
}

#[test]
fn candidate_repositories_use_canonical_lockfile_ids() {
    let resolver = Resolver::new(
        PathBuf::from("maven-cache"),
        vec![
            Repository {
                name: "modmaven".to_string(),
                url: "https://modmaven.example".to_string(),
            },
            Repository {
                name: "maven-central".to_string(),
                url: "https://central.example".to_string(),
            },
            Repository {
                name: "blamejared".to_string(),
                url: "https://blamejared.example".to_string(),
            },
            Repository {
                name: "jei".to_string(),
                url: "https://jei.example".to_string(),
            },
        ],
        false,
        false,
        Vec::new(),
        None,
        None,
        test_cancellation_token(),
    )
    .expect("resolver should build");

    let central_coordinate =
        MavenCoordinate::parse("org.example:artifact:1.0.0").expect("coordinate should parse");
    assert_eq!(
        resolver
            .candidate_repositories(&central_coordinate)
            .iter()
            .map(|repository| repository.name.as_str())
            .collect::<Vec<_>>(),
        vec!["maven-central"]
    );

    let jei_coordinate =
        MavenCoordinate::parse("mezz.jei:jei-1.19.2:1.0.0").expect("coordinate should parse");
    assert_eq!(
        resolver
            .candidate_repositories(&jei_coordinate)
            .iter()
            .map(|repository| repository.name.as_str())
            .collect::<Vec<_>>(),
        vec!["blamejared", "jei"]
    );
}

#[test]
fn copy_file_to_path_checked_rejects_temp_sha1_failure() {
    let test_dir = TestDir::new("copy-file-temp-sha1-failure");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"bad").expect("source should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    let error = copy_file_to_path_checked(&source, &destination, Some(&expected_hash))
        .expect_err("bad source should fail expected content hash validation");

    assert!(
        error.to_string().contains("Copied local artifact"),
        "{error:?}"
    );
    assert!(!destination.exists());
    assert_eq!(matching_siblings(&destination, "tmp").len(), 0);
}

#[test]
fn copy_file_to_path_checked_replaces_bad_final_artifact_and_cleans_bad_file() {
    let test_dir = TestDir::new("copy-file-replaces-bad-final");
    let source = test_dir.path.join("source.jar");
    let destination = test_dir.path.join("artifact.jar");
    fs::write(&source, b"good").expect("source should be written");
    fs::write(&destination, b"bad").expect("destination should be written");

    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    copy_file_to_path_checked(&source, &destination, Some(&expected_hash))
        .expect("good source should replace corrupt artifact");

    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(matching_siblings(&destination, "bad").len(), 0);
}

#[test]
fn download_to_path_retries_after_temp_sha1_failure() {
    let test_dir = TestDir::new("download-retry-temp-sha1-failure");
    let destination = test_dir.path.join("artifact.jar");
    let expected_hash = ContentHash::from_bytes(b"good", ContentHashAlgorithm::Blake3);
    let (url, server) = serve_http_bodies(vec![b"bad".to_vec(), b"good".to_vec()]);
    let cancellation_token = test_cancellation_token();

    download_to_path_overwrite_with_expected_hash(
        None,
        &cancellation_token,
        &Client::new(),
        &url,
        &destination,
        false,
        &expected_hash,
    )
    .expect("download should retry and write good artifact");
    server.join().expect("test server should finish");

    assert_eq!(
        fs::read(&destination).expect("destination should remain readable"),
        b"good"
    );
    assert_eq!(
        ContentHash::from_path(&destination, ContentHashAlgorithm::Blake3)
            .expect("destination should hash"),
        expected_hash
    );
    assert_eq!(matching_siblings(&destination, "tmp").len(), 0);
}

#[test]
fn replace_artifact_file_replaces_existing_destination_under_lock() {
    let test_dir = TestDir::new("replace-existing-artifact");
    let destination = test_dir.path.join("artifact.jar");
    let temporary = test_dir.path.join("artifact.jar.tmp");
    fs::write(&destination, b"old").expect("destination should be written");
    fs::write(&temporary, b"new").expect("temporary should be written");
    let lock_path = artifact_lock_path(&destination).expect("artifact should have lock path");
    let _lock =
        ArtifactLock::acquire(&lock_path, destination.display().to_string()).expect("writer lock");

    replace_artifact_file(&temporary, &destination).expect("artifact should be replaced");

    assert_eq!(
        fs::read(&destination).expect("destination should be readable"),
        b"new"
    );
    assert!(!temporary.exists());
}

#[cfg(windows)]
#[test]
fn replace_artifact_file_retries_transient_windows_sharing() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let test_dir = TestDir::new("replace-sharing-artifact");
    let destination = test_dir.path.join("artifact.jar");
    let temporary = test_dir.path.join("artifact.jar.tmp");
    fs::write(&temporary, b"verified bytes").expect("temporary should be written");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&temporary)
        .expect("temporary should be held without delete sharing");
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        drop(held);
    });
    replace_artifact_file(&temporary, &destination).expect("short sharing hold should clear");
    release.join().expect("holding thread should finish");
    assert_eq!(fs::read(&destination).unwrap(), b"verified bytes");
    assert!(!temporary.exists());
}

#[test]
fn write_unique_temp_file_uses_artifact_sibling() {
    let test_dir = TestDir::new("write-unique-temp-file");
    let artifact = test_dir.path.join("artifact.jar");

    let first = write_unique_temp_file(&artifact, b"first").expect("first temp should be written");
    let second =
        write_unique_temp_file(&artifact, b"second").expect("second temp should be written");

    assert_ne!(first, second);
    assert_eq!(first.parent(), artifact.parent());
    assert_eq!(second.parent(), artifact.parent());
    assert_eq!(fs::read(first).expect("first temp should read"), b"first");
    assert_eq!(
        fs::read(second).expect("second temp should read"),
        b"second"
    );
}

fn matching_siblings(path: &Path, kind: &str) -> Vec<PathBuf> {
    let parent = path.parent().expect("path should have parent");
    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .expect("path should have filename");
    let prefix = format!("{file_name}.{kind}.");
    let mut paths = fs::read_dir(parent)
        .expect("parent should read")
        .map(|entry| entry.expect("entry should read").path())
        .filter(|entry_path| {
            entry_path
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.starts_with(&prefix))
        })
        .collect::<Vec<_>>();
    paths.sort();
    paths
}
