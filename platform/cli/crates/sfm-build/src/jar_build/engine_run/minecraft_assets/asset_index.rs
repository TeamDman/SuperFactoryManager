use crate::cancellation::CancellationToken;
use crate::jar_build::engine::MinecraftAssetIndexJson;
use crate::jar_build::engine::acquire_named_frozen_download;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use reqwest::blocking::Client;
use std::path::Path;

const MAX_MINECRAFT_ASSET_INDEX_BYTES: u64 = 16 * 1024 * 1024;

#[expect(
    clippy::too_many_arguments,
    reason = "The selected cache, cancellation, and exact parent pin also apply to the missing-only acquisition."
)]
pub(super) fn acquire_checked_asset_index(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    expected: &ContentHash,
    size: u64,
    before_missing_effect: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<MinecraftAssetIndexJson> {
    eyre::ensure!(
        expected.algorithm == ContentHashAlgorithm::Sha1,
        "Minecraft asset index requires a SHA-1 parent pin"
    );
    eyre::ensure!(
        size <= MAX_MINECRAFT_ASSET_INDEX_BYTES,
        "Minecraft asset index exceeds bounded byte limit"
    );
    let raw = acquire_named_frozen_download(
        cache_owner,
        cancellation,
        client,
        url,
        path,
        expected,
        MAX_MINECRAFT_ASSET_INDEX_BYTES,
        Some(size),
        before_missing_effect,
    )?;
    Ok(facet_json::from_slice(&raw)?)
}

#[cfg(test)]
mod asset_index_cache_tests {
    use super::MAX_MINECRAFT_ASSET_INDEX_BYTES;
    use super::acquire_checked_asset_index;
    use crate::cancellation::CancellationToken;
    use crate::jar_build::engine::MinecraftAssetIndex;
    use crate::jar_build::engine::frozen_asset_index_name;
    use crate::jar_build::engine::frozen_version_metadata_path;
    use crate::jar_build::hash::ContentHash;
    use crate::jar_build::hash::ContentHashAlgorithm;
    use reqwest::blocking::Client;
    use std::fs;
    use std::path::Path;

    #[test]
    fn changed_index_bytes_get_distinct_launch_names_and_shared_cache_paths() -> eyre::Result<()> {
        let before = ContentHash::from_bytes(b"before", ContentHashAlgorithm::Sha1);
        let after = ContentHash::from_bytes(b"after", ContentHashAlgorithm::Sha1);
        let old_name = frozen_asset_index_name("30", &before)?;
        let new_name = frozen_asset_index_name("30", &after)?;
        assert_ne!(old_name, new_name);
        assert!(old_name.starts_with("30-"));
        assert!(new_name.starts_with("30-"));
        drop(frozen_asset_index_name("../30", &after).unwrap_err());
        drop(
            frozen_asset_index_name(
                "30",
                &ContentHash::from_bytes(b"after", ContentHashAlgorithm::Blake3),
            )
            .unwrap_err(),
        );
        let old_path = frozen_version_metadata_path(
            Path::new("minecraft"),
            "26.1.2",
            "https://piston-meta.mojang.com/v1/packages/1111111111111111111111111111111111111111/26.1.2.json",
        )?;
        let new_path = frozen_version_metadata_path(
            Path::new("minecraft"),
            "26.1.2",
            "https://piston-meta.mojang.com/v1/packages/2222222222222222222222222222222222222222/26.1.2.json",
        )?;
        assert_ne!(old_path, new_path);
        assert_eq!(old_path.parent(), new_path.parent());
        drop(
            frozen_version_metadata_path(
                Path::new("minecraft"),
                "26.1.2",
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
            )
            .unwrap_err(),
        );
        Ok(())
    }

    #[test]
    fn asset_index_cache_requires_parent_hash_and_size_on_every_hit() -> eyre::Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("indexes/fixture.json");
        fs::create_dir_all(path.parent().expect("index has a parent"))?;
        let raw = b"{\"objects\":{}}";
        let expected = ContentHash::from_bytes(raw, ContentHashAlgorithm::Sha1);
        let metadata = format!(
            "{{\"id\":\"fixture\",\"url\":\"http://127.0.0.1:1/no-download\",\"sha1\":\"{}\",\"size\":{}}}",
            expected.hex(),
            raw.len()
        );
        let index: MinecraftAssetIndex = facet_json::from_str(&metadata)?;
        facet_json::from_str::<MinecraftAssetIndex>(
            "{\"id\":\"fixture\",\"url\":\"http://127.0.0.1:1/no-download\"}",
        )
        .unwrap_err();
        fs::write(&path, raw)?;
        let client = Client::builder().no_proxy().build()?;
        let cancel = CancellationToken::new();
        let acquire = |hash: &ContentHash, size, before_download: fn() -> eyre::Result<()>| {
            acquire_checked_asset_index(
                None,
                &cancel,
                &client,
                &index.url,
                &path,
                hash,
                size,
                before_download,
            )
        };
        let parsed = acquire(&index.sha1, index.size, || {
            eyre::bail!("valid cache hit unexpectedly attempted a download");
        })?;
        assert!(parsed.objects.is_empty());
        let wrong_algorithm = ContentHash::from_bytes(raw, ContentHashAlgorithm::Blake3);
        drop(acquire(&wrong_algorithm, index.size, || Ok(())).unwrap_err());
        drop(
            acquire(&index.sha1, index.size + 1, || {
                eyre::bail!("size mismatch unexpectedly attempted a download");
            })
            .unwrap_err(),
        );
        let same_size_damage = b"{\"objects\":[]}";
        assert_eq!(same_size_damage.len(), raw.len());
        fs::write(&path, same_size_damage)?;
        let damaged = fs::read(&path)?;
        drop(
            acquire(&index.sha1, index.size, || {
                eyre::bail!("corrupt cache unexpectedly attempted a download");
            })
            .unwrap_err(),
        );
        assert_eq!(fs::read(&path)?, damaged);
        fs::remove_file(&path)?;
        let interrupted = acquire(&index.sha1, index.size, || {
            eyre::bail!("simulated interruption before download");
        })
        .expect_err("missing index must not be admitted");
        assert!(interrupted.to_string().contains("simulated interruption"));
        assert!(!path.exists());
        let partial = &raw[..raw.len() - 1];
        fs::write(&path, partial)?;
        let partial_error = acquire(&index.sha1, index.size, || {
            eyre::bail!("partial index requires a verified download");
        })
        .expect_err("partial index must not be admitted");
        assert!(
            partial_error
                .to_string()
                .contains("named frozen cache size mismatch")
        );
        assert_eq!(fs::read(&path)?, partial);
        drop(acquire(&index.sha1, MAX_MINECRAFT_ASSET_INDEX_BYTES + 1, || Ok(())).unwrap_err());
        Ok(())
    }
}
