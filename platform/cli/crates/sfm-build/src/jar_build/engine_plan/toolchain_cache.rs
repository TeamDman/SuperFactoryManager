use crate::cancellation::CancellationToken;
use crate::jar_build::engine::native_cache_root::NativeCacheRoot;
use crate::paths::CacheHome;
use crate::paths::CacheHomeRequired;
use eyre::Result;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn common_toolchain_cache_dir(cache_home: &CacheHome) -> PathBuf {
    cache_home.0.join("minecraft-toolchain")
}

// A selected native root owns both immutable downloads and derived outputs.
// Branch-worktree adapters use the invocation-selected default cache;
// catalog entry points select their checkout root before reaching this planner.
pub(super) fn selected_common_toolchain_cache_dir(
    root: Option<&NativeCacheRoot>,
    cache_home: Option<&CacheHome>,
    cancellation_token: &CancellationToken,
) -> Result<PathBuf> {
    let Some(root) = root else {
        let cache_home = cache_home.ok_or(CacheHomeRequired)?;
        return Ok(common_toolchain_cache_dir(cache_home));
    };
    for relative in [
        "minecraft-toolchain/maven",
        "minecraft-toolchain/minecraft/versions",
        "minecraft-toolchain/minecraft/assets",
        "minecraft-toolchain/minecraft/libraries",
        "minecraft-toolchain/jbrsdk",
    ] {
        root.prepare_directory(relative, cancellation_token)?;
    }
    Ok(root.path().join("minecraft-toolchain"))
}

#[cfg(all(test, windows))]
mod selected_common_cache_tests {
    use super::common_toolchain_cache_dir;
    use super::selected_common_toolchain_cache_dir;
    use crate::artifact_lock::ArtifactReadLock;
    use crate::cancellation::CancellationToken;
    use crate::jar_build::engine::acquire_named_frozen_download;
    use crate::jar_build::engine::acquire_named_frozen_download_verified;
    #[cfg(test)]
    use crate::jar_build::engine::engine_mappings_compare_artifacts::artifact_lock_path;
    use crate::jar_build::engine::native_cache_root::NativeCacheRoot;
    use crate::jar_build::engine::verify_named_download_bytes;
    use crate::jar_build::hash::ContentHash;
    use crate::jar_build::hash::ContentHashAlgorithm;
    use crate::paths::CacheHome;
    use eyre::Result;
    use reqwest::blocking::Client as BlockingClient;
    use std::fs;
    use std::io::ErrorKind;
    use std::io::Read;
    use std::io::Write;
    use std::net::Ipv4Addr;
    use std::net::SocketAddr;
    use std::net::TcpListener;
    use std::path::Path;
    use std::thread;
    use std::time::Duration;
    use std::time::Instant;

    #[test]
    fn explicit_native_root_guards_downloads_and_outputs_under_one_owner() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let repository = fixture.path().join("repository");
        let project = repository.join("platform/minecraft/projections/dev/mc-1.19.2");
        let other_project = repository.join("platform/minecraft/projections/extended/mc-1.19.2");
        let java = fixture.path().join("sdk");
        fs::create_dir_all(&project)?;
        fs::create_dir_all(&other_project)?;
        fs::create_dir(&java)?;
        let logical = repository.join("sfm-toolchain-data");
        let cancellation = CancellationToken::new();
        let owner =
            NativeCacheRoot::acquire(&logical, &repository, &project, &java, &cancellation)?;
        let common = selected_common_toolchain_cache_dir(Some(&owner), None, &cancellation)?;
        assert_eq!(common, logical.join("minecraft-toolchain"));
        assert!(common.join("maven").is_dir());
        assert!(common.join("minecraft/versions").is_dir());
        assert!(common.join("minecraft/assets").is_dir());
        assert!(!project.join("build/sfm-toolchain/maven").exists());
        let other_owner =
            NativeCacheRoot::acquire(&logical, &repository, &other_project, &java, &cancellation)?;
        let other_common =
            selected_common_toolchain_cache_dir(Some(&other_owner), None, &cancellation)?;
        assert_eq!(other_common, common);
        let shared = common.join("maven/org/example/fixture.jar");
        let bytes = b"one checked fixture artifact";
        let expected = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Sha1);
        let (address, server) = serve_cache_fixture(bytes)?;
        let client = BlockingClient::builder().no_proxy().build()?;
        let url = format!("http://{address}/fixture.jar");
        let first = acquire_named_frozen_download(
            Some(&owner),
            &cancellation,
            &client,
            &url,
            &shared,
            &expected,
            bytes.len() as u64,
            Some(bytes.len() as u64),
            || Ok(()),
        )?;
        server.join().expect("fixture HTTP thread panicked")?;
        let cached = other_common.join("maven/org/example/fixture.jar");
        let second = acquire_named_frozen_download_verified(
            Some(&other_owner),
            &cancellation,
            &client,
            "http://127.0.0.1:1/no-second-request",
            &cached,
            bytes.len() as u64,
            |actual| {
                let reader = ArtifactReadLock::try_acquire(
                    artifact_lock_path(&cached)?,
                    "parallel fixture reader",
                )?;
                eyre::ensure!(
                    reader.is_some(),
                    "a verified cache hit must admit concurrent readers"
                );
                verify_named_download_bytes(actual, &expected, Some(bytes.len() as u64))
            },
            || {
                eyre::bail!("second owner unexpectedly attempted a missing download");
            },
        )?;
        assert_eq!(first, bytes);
        assert_eq!(second, bytes);
        assert_eq!(
            fs::read(other_common.join("maven/org/example/fixture.jar"))?,
            bytes
        );
        assert_unsafe_cache_parent_is_rejected(
            &common,
            &owner,
            &cancellation,
            &client,
            &expected,
            bytes.len() as u64,
        )?;
        assert_ne!(
            owner.prepare_directory("projects/dev", &cancellation)?,
            other_owner.prepare_directory("projects/extended", &cancellation)?
        );
        let cache_home = CacheHome(fixture.path().join("application-cache"));
        assert_eq!(
            selected_common_toolchain_cache_dir(None, Some(&cache_home), &cancellation)?,
            common_toolchain_cache_dir(&cache_home)
        );
        drop(selected_common_toolchain_cache_dir(None, None, &cancellation).unwrap_err());
        Ok(())
    }

    fn assert_unsafe_cache_parent_is_rejected(
        common: &Path,
        owner: &NativeCacheRoot,
        cancellation: &CancellationToken,
        client: &BlockingClient,
        expected: &ContentHash,
        size: u64,
    ) -> Result<()> {
        let blocked_parent = common.join("minecraft/assets/indexes");
        fs::write(
            &blocked_parent,
            b"unexpected file in place of index directory",
        )?;
        let blocked_index = blocked_parent.join("fixture.json");
        let Err(_) = acquire_named_frozen_download(
            Some(owner),
            cancellation,
            client,
            "http://127.0.0.1:1/no-request",
            &blocked_index,
            expected,
            size,
            Some(size),
            || {
                eyre::bail!("unsafe parent unexpectedly reached acquisition");
            },
        ) else {
            panic!("unsafe cache parent was accepted");
        };
        assert_eq!(
            fs::read(&blocked_parent)?,
            b"unexpected file in place of index directory"
        );
        assert!(!blocked_index.exists());
        Ok(())
    }

    fn serve_cache_fixture(
        bytes: &'static [u8],
    ) -> Result<(SocketAddr, thread::JoinHandle<Result<()>>)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let server = thread::spawn(move || -> Result<()> {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        eyre::ensure!(Instant::now() < deadline, "fixture HTTP accept timed out");
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => return Err(error.into()),
                }
            };
            stream.set_nonblocking(false)?;
            stream.set_read_timeout(Some(Duration::from_secs(3)))?;
            stream.set_write_timeout(Some(Duration::from_secs(3)))?;
            let mut request = [0_u8; 4096];
            eyre::ensure!(stream.read(&mut request)? > 0, "empty fixture request");
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )?;
            stream.write_all(bytes)?;
            Ok(())
        });
        Ok((address, server))
    }
}
