use super::materialize_source_build::prepare_source_build_checkout;
use super::source_build_process::run_source_build_process;
use crate::cancellation::CancellationToken;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::cargo_source_jdk;
use crate::jar_build::cargo_source_jdk::PreparedSdk;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::SourceBuildCheckout;
use crate::jar_build::vox_producer_contract;
use sfm_lockfile::SourceBuildProvenance;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use tracing::debug;
use tracing::info;

pub(super) fn materialize_cargo_source_build(
    host: &MinecraftToolchainEnvironment,
    trust_config: &JavaTrustConfig,
    cancellation_token: &CancellationToken,
    checkout: SourceBuildCheckout<'_>,
    coordinate: &MavenCoordinate,
    cache_dir: &Path,
    source_build: &SourceBuildProvenance,
) -> eyre::Result<()> {
    let SourceBuildCheckout {
        remote_url,
        commit,
        checkout_dir,
        repository_dir,
    } = checkout;
    cancellation_token.bail_if_cancelled()?;
    if source_build.tasks.is_empty() {
        eyre::bail!("Source build for {remote_url}@{commit} has no Cargo command");
    }
    // Protect the coordinate itself: a missing environment key must never
    // downgrade this producer to the generic Cargo/trust route.
    let prepared_sdk = cargo_source_jdk::preflight(
        host,
        &coordinate.to_string(),
        remote_url,
        commit,
        source_build,
    )?;
    let trust = if prepared_sdk.is_some() {
        trust_config.for_major(21)?
    } else {
        trust_config.shared()?
    };
    if prepared_sdk.is_some() {
        // The pinned Vox xtask has no explicit per-tool trust mechanism.
        // Refuse before this function materializes a checkout or acquires/probes
        // an SDK. Do not send ignored variables or a stderr-producing JTO.
        PreparedSdk::require_trust_support(trust.is_some())?;
    }
    prepare_source_build_checkout(
        cancellation_token,
        remote_url,
        commit,
        checkout_dir,
        repository_dir,
    )?;
    cancellation_token.bail_if_cancelled()?;
    let mut source_sdk = prepared_sdk
        .map(|prepared| prepared.acquire(cache_dir, cancellation_token))
        .transpose()?;
    info!(target: ENGINE_TRACE_TARGET,
        remote = remote_url, commit, checkout = %checkout_dir.display(),
        tasks = ?source_build.tasks, output = %source_build.output_path.display(),
        "running Cargo source build"
    );
    let mut command = Command::new("cargo");
    let cargo_target_dir = cargo_source_build_target_dir(host.source_build_root()?, checkout_dir);
    command
        .current_dir(checkout_dir)
        .args(&source_build.tasks)
        .env("CARGO_TARGET_DIR", &cargo_target_dir);
    debug!(target: ENGINE_TRACE_TARGET, target_dir = %cargo_target_dir.display(), "using compact Cargo target directory");
    for (key, value) in &source_build.environment {
        // The full declaration stays in source_build/provenance. Its platform
        // keys are not inputs understood by this exact producer source.
        if source_sdk.is_some()
            && matches!(
                key.as_str(),
                vox_producer_contract::WINDOWS_KEY | vox_producer_contract::LINUX_KEY
            )
        {
            continue;
        }
        command.env(key, value);
    }
    if let Some(sdk) = &mut source_sdk {
        sdk.configure(&mut command, cancellation_token)?;
    }
    if let Some(trust) = &trust {
        // Only generic non-Vox producers can reach this existing nested route.
        trust.apply_nested(&mut command)?;
        info!(target: ENGINE_TRACE_TARGET, trust_store_sha256 = %trust.identity(), "source-build-cargo selected explicit Java trust store");
    }
    cancellation_token.bail_if_cancelled()?;
    let result = run_source_build_process(cancellation_token, &mut command, "source-build-cargo");
    if let Some(trust) = &trust {
        trust.recheck()?;
    }
    if let Some(sdk) = &mut source_sdk {
        sdk.recheck(cancellation_token)?;
    }
    result
}

pub(in crate::jar_build::engine) fn cargo_source_build_target_dir(
    root: &Path,
    checkout_dir: &Path,
) -> PathBuf {
    let checkout_name = checkout_dir
        .file_name()
        .map_or_else(|| PathBuf::from("source-build"), PathBuf::from);
    root.join("sfm-cargo-target").join(checkout_name)
}
