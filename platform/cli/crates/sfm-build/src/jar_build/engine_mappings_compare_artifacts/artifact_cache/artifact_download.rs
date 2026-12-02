use super::artifact_paths::replace_artifact_file;
use super::artifact_paths::write_unique_temp_file;
use super::artifact_reuse::existing_file_matches_hash;
use super::artifact_reuse::prepare_existing_artifact_for_reuse;
use super::artifact_reuse::remove_bad_artifacts_for;
use super::guarded_artifact_lock::acquire_artifact_path_lock_cancellable;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::DOWNLOAD_RETRY_ATTEMPTS;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::hash::ContentHash;
use eyre::Context as _;
use reqwest::blocking::Client;
use std::fs;
use std::path::Path;
use tracing::debug;
#[cfg(feature = "tracing_detailed")]
use tracing::debug_span;
use tracing::info;
use tracing::warn;

pub(in crate::jar_build::engine) fn download_to_path(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
) -> eyre::Result<()> {
    download_to_path_overwrite(cache_owner, cancellation_token, client, url, path, false)
}

pub(in crate::jar_build::engine) fn download_to_path_overwrite_with_expected_hash(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    overwrite: bool,
    expected_hash: &ContentHash,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let _lock = acquire_artifact_path_lock_cancellable(cache_owner, path, cancellation_token)?;
    download_to_path_overwrite_locked(
        cancellation_token,
        client,
        url,
        path,
        overwrite,
        Some(expected_hash),
    )
}

fn download_to_path_overwrite(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    overwrite: bool,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let _lock = acquire_artifact_path_lock_cancellable(cache_owner, path, cancellation_token)?;
    download_to_path_overwrite_locked(cancellation_token, client, url, path, overwrite, None)
}

pub(in crate::jar_build::engine) fn download_to_path_overwrite_locked(
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    overwrite: bool,
    expected_hash: Option<&ContentHash>,
) -> eyre::Result<()> {
    #[cfg(feature = "tracing_detailed")]
    let _span = debug_span!(target: ENGINE_TRACE_TARGET,
        "download_to_path",
        url,
        path = %path.display(),
        overwrite,
        expected_hash = expected_hash.map(ToString::to_string),
    )
    .entered();
    cancellation_token.bail_if_cancelled()?;
    prepare_existing_artifact_for_reuse(path, expected_hash)?;

    if path.is_file() && !overwrite {
        debug!(target: ENGINE_TRACE_TARGET,
            path = %path.display(),
            url,
            "download cache hit"
        );
        return Ok(());
    }
    if path.is_file()
        && expected_hash
            .is_some_and(|expected| existing_file_matches_hash(path, expected).unwrap_or(false))
    {
        debug!(target: ENGINE_TRACE_TARGET,
            path = %path.display(),
            url,
            "download cache hit after lock wait"
        );
        return Ok(());
    }

    info!(target: ENGINE_TRACE_TARGET,
        path = %path.display(),
        url,
        overwrite,
        "download cache miss"
    );
    let mut last_error = None;
    for attempt in 1..=DOWNLOAD_RETRY_ATTEMPTS {
        cancellation_token.bail_if_cancelled()?;
        match download_to_path_once(cancellation_token, client, url, path, expected_hash) {
            Ok(()) => {
                remove_bad_artifacts_for(path)?;
                return Ok(());
            }
            Err(error) => {
                if cancellation_token.is_cancelled() {
                    return Err(error);
                }
                warn!(target: ENGINE_TRACE_TARGET,
                    path = %path.display(),
                    url,
                    attempt,
                    attempts = DOWNLOAD_RETRY_ATTEMPTS,
                    error = %error,
                    "download attempt failed"
                );
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| eyre::eyre!("Download failed for {url}")))
}

fn download_to_path_once(
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    expected_hash: Option<&ContentHash>,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("Path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)?;
    let response = client
        .get(url)
        .send()
        .wrap_err_with(|| format!("Failed to request {url}"))?;
    cancellation_token.bail_if_cancelled()?;
    if !response.status().is_success() {
        eyre::bail!("Failed to download {url}: HTTP {}", response.status());
    }
    let bytes = response
        .bytes()
        .wrap_err_with(|| format!("Failed to read response body for {url}"))?;
    cancellation_token.bail_if_cancelled()?;
    let temporary_path = write_unique_temp_file(path, bytes.as_ref())?;
    if let Some(expected_hash) = expected_hash {
        let actual_hash = ContentHash::from_path(&temporary_path, expected_hash.algorithm)?;
        if actual_hash != *expected_hash {
            let _ = fs::remove_file(&temporary_path);
            eyre::bail!(
                "Downloaded {} with content hash {}, expected {}",
                path.display(),
                actual_hash,
                expected_hash
            );
        }
    }
    replace_artifact_file(&temporary_path, path)
}
