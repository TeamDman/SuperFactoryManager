use crate::cancellation::CancellationToken;
use crate::jar_build::authenticated_minecraft_inputs;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_execute::required_minecraft_mapping_url;
use crate::jar_build::engine::engine_mappings_compare_artifacts::acquire_artifact_path_lock_cancellable;
use crate::jar_build::engine::engine_mappings_compare_artifacts::acquire_artifact_path_read_lock_cancellable;
use crate::jar_build::engine::engine_mappings_compare_artifacts::download_to_path;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_unique_temp_file;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::native_cache_root;
use eyre::Context;
use reqwest::blocking::Client;
use sfm_core::hash::ContentHash;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

pub(in crate::jar_build::engine) fn download_compile_child(
    context: &ExecutionContext<'_>,
    client: &Client,
    role: authenticated_minecraft_inputs::MinecraftCompileDownload,
    path: &Path,
) -> eyre::Result<()> {
    use authenticated_minecraft_inputs::MinecraftCompileDownload as Role;

    if let Some(inputs) = &context.plan.minecraft.authenticated_inputs {
        context.plan.recheck_named_inputs()?;
        let request = inputs.download(role)?;
        return acquire_authenticated_child(context, client, inputs, request, path);
    }
    let url = match role {
        Role::ClientJar => &context.plan.minecraft.client_jar_url,
        Role::ServerJar => &context.plan.minecraft.server_jar_url,
        Role::ClientMappings => required_minecraft_mapping_url(
            context,
            context.plan.minecraft.client_mappings_url.as_deref(),
            "client",
        )?,
        Role::ServerMappings => required_minecraft_mapping_url(
            context,
            context.plan.minecraft.server_mappings_url.as_deref(),
            "server",
        )?,
    };
    download_to_path(
        context.plan.cache_owner.as_deref(),
        &context.cancellation_token,
        client,
        url,
        path,
    )
}

pub(in crate::jar_build::engine) fn acquire_authenticated_child(
    context: &ExecutionContext<'_>,
    client: &Client,
    inputs: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
    request: &authenticated_minecraft_inputs::AuthenticatedMinecraftChild,
    path: &Path,
) -> eyre::Result<()> {
    context.plan.recheck_named_inputs()?;
    acquire_authenticated_child_bytes(context, client, inputs, request, path)
}

// Cached library batches bracket this helper with exact-project checks. Every
// cache miss still rechecks the real owner immediately before each effect.
pub(in crate::jar_build::engine) fn acquire_authenticated_child_bytes(
    context: &ExecutionContext<'_>,
    client: &Client,
    inputs: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
    request: &authenticated_minecraft_inputs::AuthenticatedMinecraftChild,
    path: &Path,
) -> eyre::Result<()> {
    let raw = acquire_named_frozen_download(
        context.plan.cache_owner.as_deref(),
        &context.cancellation_token,
        client,
        request.url(),
        path,
        request.expected_hash(),
        request.expected_bytes(),
        Some(request.expected_bytes()),
        || context.plan.before_named_acquisition(),
    )?;
    inputs.verify_child_bytes(request, &raw)?;
    context.assert_allowed_input(path)?;
    Ok(())
}

pub(in crate::jar_build::engine) fn read_named_authenticated_file(
    path: &Path,
    maximum: u64,
) -> eyre::Result<Vec<u8>> {
    let mut raw = Vec::new();
    File::open(path)?
        .take(
            maximum
                .checked_add(1)
                .ok_or_else(|| eyre::eyre!("authenticated byte limit overflow"))?,
        )
        .read_to_end(&mut raw)?;
    eyre::ensure!(
        u64::try_from(raw.len())? <= maximum,
        "authenticated input exceeds its bounded byte limit: {}",
        path.display()
    );
    Ok(raw)
}

/// Exact missing-only acquisition. Existing corrupt bytes refuse under lock
/// without quarantine, repair, replacement or .bad sibling cleanup.
#[expect(
    clippy::too_many_arguments,
    reason = "The missing-effect callback retains the exact owner before acquisition and publication."
)]
pub(in crate::jar_build::engine) fn acquire_named_frozen_download(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    expected: &ContentHash,
    maximum: u64,
    exact_size: Option<u64>,
    before_missing_effect: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Vec<u8>> {
    acquire_named_frozen_download_verified(
        cache_owner,
        cancellation,
        client,
        url,
        path,
        maximum,
        |bytes| verify_named_download_bytes(bytes, expected, exact_size),
        before_missing_effect,
    )
}

// Keep complete SHA-256 supplement pins outside the legacy 20-byte ContentHash
// representation. Both algorithms use this same locked, create-only path.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "Keep missing-only acquisition, all verification boundaries and one terminal observation on every returned result together."
)]
#[tracing::instrument(target = "sfm_build::jar_build::engine", name = "named_input_acquisition", level = "info", skip_all, fields(artifact_path = %path.display()))]
pub(in crate::jar_build::engine) fn acquire_named_frozen_download_verified(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    cancellation: &CancellationToken,
    client: &Client,
    url: &str,
    path: &Path,
    maximum: u64,
    verify: impl Fn(&[u8]) -> eyre::Result<()>,
    before_missing_effect: impl Fn() -> eyre::Result<()>,
) -> eyre::Result<Vec<u8>> {
    let operation_id = tracing::Span::current().id().map(|id| id.into_u64());
    let started = Instant::now();
    let mut acquisition_source = "not_selected";
    let mut observed_bytes = None;
    let mut network_request_attempts = 0_u64;
    let mut published = false;
    let result = (|| -> eyre::Result<Vec<u8>> {
        cancellation.bail_if_cancelled()?;
        let mut existing = || -> eyre::Result<Option<Vec<u8>>> {
            let metadata = match fs::symlink_metadata(path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            acquisition_source = "existing";
            require_named_regular_file(path, &metadata)?;
            let bytes = read_named_authenticated_file(path, maximum)?;
            let length = u64::try_from(bytes.len())?;
            observed_bytes = Some(length);
            verify(&bytes)?;
            tracing::info!(target: ENGINE_TRACE_TARGET,
                phase = "named_input.acquire",
                event = "verified_existing",
                operation_id,
                verified_bytes = length,
                "named_acquisition_observation"
            );
            Ok(Some(bytes))
        };
        {
            let _reader =
                acquire_artifact_path_read_lock_cancellable(cache_owner, path, cancellation)?;
            if let Some(bytes) = existing()? {
                return Ok(bytes);
            }
        }
        // Another process can publish between releasing the read lock and acquiring the writer.
        let _writer = acquire_artifact_path_lock_cancellable(cache_owner, path, cancellation)?;
        if let Some(bytes) = existing()? {
            return Ok(bytes);
        }
        cancellation.bail_if_cancelled()?;
        before_missing_effect()?;
        cancellation.bail_if_cancelled()?;
        acquisition_source = "network";
        network_request_attempts = 1_u64;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            phase = "named_input.acquire",
            event = "network_request_started",
            operation_id,
            network_request_attempts,
            "named_acquisition_observation"
        );
        let mut response = client
            .get(url)
            .send()
            .wrap_err_with(|| format!("failed exact named request {url}"))?;
        cancellation.bail_if_cancelled()?;
        eyre::ensure!(
            response.status().is_success(),
            "exact named request failed: HTTP {}",
            response.status()
        );
        eyre::ensure!(
            response.content_length().is_none_or(|size| size <= maximum),
            "exact named response exceeds byte limit"
        );
        let mut bytes = Vec::new();
        (&mut response)
            .take(
                maximum
                    .checked_add(1)
                    .ok_or_else(|| eyre::eyre!("named response limit overflow"))?,
            )
            .read_to_end(&mut bytes)?;
        cancellation.bail_if_cancelled()?;
        eyre::ensure!(
            u64::try_from(bytes.len())? <= maximum,
            "exact named response exceeds byte limit"
        );
        observed_bytes = Some(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        verify(&bytes)?;
        cancellation.bail_if_cancelled()?;
        before_missing_effect()?;
        cancellation.bail_if_cancelled()?;
        let temporary = write_unique_temp_file(path, &bytes)?;
        // Atomic create-if-missing cannot overwrite a non-cooperating writer.
        // A failed link leaves only our recovery temporary; no prior file is moved.
        cancellation.bail_if_cancelled()?;
        before_missing_effect()?;
        cancellation.bail_if_cancelled()?;
        fs::hard_link(&temporary, path)
            .wrap_err("named destination appeared or cannot be published without replacement")?;
        published = true;
        fs::remove_file(&temporary)?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            phase = "named_input.acquire",
            event = "network_published",
            operation_id,
            verified_bytes = observed_bytes.unwrap_or(0),
            "named_acquisition_observation"
        );
        Ok(bytes)
    })();
    let elapsed_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
    let outcome = if result.is_ok() { "success" } else { "error" };
    tracing::info!(target: ENGINE_TRACE_TARGET,
        phase = "named_input.acquire",
        event = "complete",
        operation_id,
        artifact_path = %path.display(),
        outcome,
        acquisition_source,
        completed_operations = 1_u64,
        network_request_attempts,
        published,
        elapsed_us,
        observed_bytes = observed_bytes.unwrap_or(0),
        observed_bytes_known = observed_bytes.is_some(),
        measurement = "wall_duration",
        nested = true,
        "named_acquisition_observation"
    );
    result
}

pub(in crate::jar_build::engine) fn verify_named_download_bytes(
    bytes: &[u8],
    expected: &ContentHash,
    exact_size: Option<u64>,
) -> eyre::Result<()> {
    eyre::ensure!(
        exact_size.is_none_or(|size| u64::try_from(bytes.len()).ok() == Some(size)),
        "named frozen cache size mismatch; no repair performed"
    );
    eyre::ensure!(
        ContentHash::from_bytes(bytes, expected.algorithm) == *expected,
        "named frozen cache hash mismatch; no repair performed"
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn require_named_regular_file(
    path: &Path,
    metadata: &fs::Metadata,
) -> eyre::Result<()> {
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt as _;

    eyre::ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "named input is not a regular file: {}",
        path.display()
    );
    #[cfg(windows)]
    eyre::ensure!(
        metadata.file_attributes() & 0x400 == 0,
        "named input is a reparse point: {}",
        path.display()
    );
    Ok(())
}
