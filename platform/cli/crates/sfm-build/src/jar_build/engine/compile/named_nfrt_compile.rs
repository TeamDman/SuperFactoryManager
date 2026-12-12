use super::authenticated_download::acquire_named_frozen_download;
#[cfg(any(windows, target_os = "linux"))]
use super::authenticated_download::acquire_named_frozen_download_verified;
#[cfg(any(windows, target_os = "linux"))]
use super::authenticated_download::read_named_authenticated_file;
#[cfg(any(windows, target_os = "linux"))]
use super::development_neoform_source::development_neoform_source;
#[cfg(any(windows, target_os = "linux"))]
use super::neoform_compile_source::NeoformCompileSource;
use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::authenticated_minecraft_inputs;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::binary_neoform_cache::BINARY_NEOFORM_CACHE_DIRECTORY;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::binary_neoform_cache::BinaryNeoformCache;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::binary_neoform_compile::produce_binary_neoform_classes_jar;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::derived_toolchain_cache;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::NamedSourceOrigin;
#[cfg(all(test, windows))]
use crate::jar_build::engine::catalog_release::CatalogReleasePackagingPolicy;
#[cfg(all(test, windows))]
use crate::jar_build::engine::catalog_release::catalog_release_implementation_title;
#[cfg(all(test, windows))]
use crate::jar_build::engine::catalog_release::stage_synthesized_antlr_grammar_resources;
use crate::jar_build::engine::engine_mappings_compare_artifacts::plain_artifact;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::engine_run::execute_project_build;
#[cfg(all(test, windows))]
use crate::jar_build::engine::jar::copy_named_neoform_package;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::model::MavenCoordinate;
use crate::jar_build::engine::model::MinecraftPlan;
use crate::jar_build::engine::model::frozen_version_metadata_path;
use crate::jar_build::engine::native_cache_root;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::resolve::Resolver;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::engine::resolve::maven_cache_path_for;
#[cfg(windows)]
use crate::jar_build::local_dependency_cache::LocalDependencyCache as NamedDependencyCache;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::local_dependency_cache::environment_allows_reuse;
#[cfg(target_os = "linux")]
use crate::jar_build::local_dependency_cache::linux::LocalDependencyCache as NamedDependencyCache;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::local_dependency_image::LocalDependencyImage;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::local_dependency_key::LocalDependencyKey;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::neoform_cache_maintenance::NEOFORM_CACHE_DIRECTORY;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::nfrt_launch_contract::PreparedNfrtInvocationInput;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::nfrt_owned_host;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::nfrt_requests::NfrtRequestCatalog;
#[cfg(any(windows, target_os = "linux"))]
use crate::jdk;
use crate::source_projection;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
#[cfg(any(windows, target_os = "linux"))]
use crate::source_projection::nfrt_project_owner::NfrtProjectOwner;
#[cfg(any(windows, target_os = "linux"))]
use crate::source_projection::nfrt_tool_sdk::NfrtToolSdk;
use reqwest::blocking::Client;
#[cfg(any(windows, target_os = "linux"))]
use sha2::digest::Output;
#[cfg(any(windows, target_os = "linux"))]
use std::fs;
use std::path::Path;
#[cfg(any(windows, target_os = "linux"))]
use std::path::PathBuf;
#[cfg(any(windows, target_os = "linux"))]
use std::process::id as process_id;
#[cfg(any(windows, target_os = "linux"))]
use std::sync::Arc;
use std::time::Instant;
#[cfg(any(windows, target_os = "linux"))]
use std::time::SystemTime;
#[cfg(any(windows, target_os = "linux"))]
use std::time::UNIX_EPOCH;

pub(in crate::jar_build::engine) const NEOFORM_RUNTIME_COORDINATE: &str =
    "net.neoforged:neoform-runtime:2.0.19:all";

#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build::engine) fn resolve_development_minecraft_plan(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    project: &CatalogOwnedProject,
    profile: &str,
    minecraft_cache: &Path,
    client: &Client,
    cancellation: &CancellationToken,
) -> eyre::Result<MinecraftPlan> {
    use authenticated_minecraft_inputs::MinecraftCompileDownload as Role;
    let source = development_neoform_source(project, profile)?;
    let request = source.dependencies.version_json_request()?;
    let pin = source.dependencies.artifact_pin(&request)?;
    let url = pin
        .url
        .as_deref()
        .ok_or_else(|| eyre::eyre!("Development version JSON pin has no exact URL"))?;
    let minecraft = &source.dependencies.receipt().minecraft_version;
    let path = frozen_version_metadata_path(minecraft_cache, minecraft, url)?;
    let raw = acquire_named_frozen_download(
        cache_owner,
        cancellation,
        client,
        url,
        &path,
        &pin.hash,
        16 * 1024 * 1024,
        None,
        || source.owner.recheck_source(),
    )?;
    let catalog = NfrtRequestCatalog::new(Arc::clone(&source.dependencies));
    let inputs = catalog.authenticate_version_json(minecraft, url, &raw)?;
    let (client_mappings_url, server_mappings_url) = inputs.compile_mapping_urls()?;
    source.owner.recheck_source()?;
    Ok(MinecraftPlan {
        version_manifest: None,
        version_json: plain_artifact(
            ArtifactId::from("minecraft-version-json"),
            url,
            path,
            ArtifactPurpose::from("exact pinned Minecraft metadata"),
        )?,
        client_jar_url: inputs.download(Role::ClientJar)?.url().to_owned(),
        server_jar_url: inputs.download(Role::ServerJar)?.url().to_owned(),
        client_mappings_url,
        server_mappings_url,
        libraries_count: inputs.libraries().count(),
        authenticated_inputs: Some(inputs),
    })
}

pub(in crate::jar_build::engine) fn resolve_catalog_minecraft_plan(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    project: &CatalogOwnedProject,
    minecraft_cache: &Path,
    client: &Client,
    cancellation: &CancellationToken,
) -> eyre::Result<Option<MinecraftPlan>> {
    use authenticated_minecraft_inputs::MinecraftCompileDownload as Role;
    let profile = project.native_profile()?;
    let Some(mc_dep) = profile
        .lock
        .dependencies
        .iter()
        .find(|d| d.id == profile.lock.platform.minecraft_dependency)
    else {
        return Ok(None);
    };
    let Some(component) = mc_dep.components.first() else {
        return Ok(None);
    };
    let artifact_id = &component.derived_checks.artifact_id;
    let Some((artifact_index, artifact)) = profile
        .lock
        .artifacts
        .iter()
        .enumerate()
        .find(|(_, a)| &a.id == artifact_id)
    else {
        return Ok(None);
    };
    let Some(url) = artifact.url.as_deref() else {
        return Ok(None);
    };
    let minecraft = &project.receipt().minecraft_version;
    let path = frozen_version_metadata_path(minecraft_cache, minecraft, url)?;
    let raw = acquire_named_frozen_download(
        cache_owner,
        cancellation,
        client,
        url,
        &path,
        &artifact.hash,
        16 * 1024 * 1024,
        None,
        || project.recheck_for_invocation(),
    )?;
    let inputs = authenticated_minecraft_inputs::authenticate_pinned_version_json(
        minecraft,
        artifact_index,
        url,
        &artifact.hash.to_string(),
        &raw,
    )?;
    let (client_mappings_url, server_mappings_url) = inputs.compile_mapping_urls()?;
    project.recheck_for_invocation()?;
    Ok(Some(MinecraftPlan {
        version_manifest: None,
        version_json: plain_artifact(
            ArtifactId::from("minecraft-version-json"),
            url,
            path,
            ArtifactPurpose::from("exact pinned Minecraft metadata"),
        )?,
        client_jar_url: inputs.download(Role::ClientJar)?.url().to_owned(),
        server_jar_url: inputs.download(Role::ServerJar)?.url().to_owned(),
        client_mappings_url,
        server_mappings_url,
        libraries_count: inputs.libraries().count(),
        authenticated_inputs: Some(inputs),
    }))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(in crate::jar_build::engine) fn resolve_development_minecraft_plan(
    _: Option<&native_cache_root::NativeCacheRoot>,
    _: &CatalogOwnedProject,
    _: &str,
    _: &Path,
    _: &Client,
    _: &CancellationToken,
) -> eyre::Result<MinecraftPlan> {
    eyre::bail!("development NeoForm requires the Windows held-input adapter")
}

// Only receipt-bound producer inputs depart from the historical Maven path.
// Verification precedes the read and no missing producer may use remote fallback.
#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build::engine) fn named_neoform_coordinate_cache_path(
    resolver: &Resolver,
    maven_cache: &Path,
    coordinate: &MavenCoordinate,
    remote: bool,
) -> eyre::Result<(PathBuf, bool)> {
    if let Some(path) = resolver.verified_producer_cache_path(coordinate)? {
        Ok((path, false))
    } else {
        Ok((maven_cache_path_for(maven_cache, coordinate), remote))
    }
}

#[cfg(any(windows, target_os = "linux"))]
#[expect(
    clippy::too_many_lines,
    reason = "Keep the three frozen acquisition authorities and their cache-miss checks together."
)]
fn acquire_named_neoform_inputs(
    context: &ExecutionContext<'_>,
    source: &NeoformCompileSource<'_>,
) -> eyre::Result<PreparedNfrtInvocationInput> {
    let project = source.owner();
    let catalog = source.catalog();
    let trust = context
        .plan
        .java_trust
        .for_major(context.plan.java.major_version)?;
    context.plan.recheck_named_inputs()?;
    context.plan.recheck_named_sdk()?;
    let java = &context.plan.java;
    let selected = jdk::ResolvedJava {
        executable: fs::canonicalize(&java.executable)?,
        home: java.home.as_ref().map(fs::canonicalize).transpose()?,
        version_output: java.version_output.clone(),
        major_version: java.major_version,
        selection: java.selection.clone(),
        pin_url: java.pin_url.clone(),
        pin_sha512: java.pin_sha512.clone(),
    };
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let invocation = format!("native-{}-{nonce}", process_id());
    let executable = read_named_authenticated_file(&selected.executable, 16 * 1024 * 1024)?;
    let export = source.export(&selected, &executable, &invocation)?;
    tracing::info!(target: ENGINE_TRACE_TARGET, target = %export.declaration().target_id,
        invocation = %export.declaration().invocation_id, "Acquiring exact named NeoForm inputs");
    let resolver = context.plan.resolver(&context.cancellation_token)?;
    let mut acquired = export.acquire_inputs(
        project,
        |request| {
            context.bail_if_cancelled()?;
            let (hash, remote) = catalog.transport_pin(request)?;
            let (path, remote) = if let Some(coordinate) = request.resolved_coordinate() {
                named_neoform_coordinate_cache_path(
                    &resolver,
                    &context.plan.maven_cache_dir,
                    &MavenCoordinate::parse(coordinate)?,
                    remote,
                )?
            } else {
                eyre::ensure!(
                    request.exact_transport_url() == Some(export.version_json_url()),
                    "NFRT original URL is not its exact version metadata"
                );
                (
                    context.plan.minecraft.version_json.cache_path.clone(),
                    remote,
                )
            };
            context.assert_allowed_input(&path)?;
            acquire_named_frozen_download(
                context.plan.cache_owner.as_deref(),
                &context.cancellation_token,
                &resolver.client,
                request.exact_transport_url().unwrap_or(""),
                &path,
                &hash,
                512 * 1024 * 1024,
                None,
                || {
                    context.plan.before_named_acquisition()?;
                    eyre::ensure!(
                        remote && request.exact_transport_url().is_some(),
                        "NFRT original cache miss has no frozen remote acquisition recipe"
                    );
                    Ok(())
                },
            )
        },
        |request| {
            context.bail_if_cancelled()?;
            let path = maven_cache_path_for(
                &context.plan.maven_cache_dir,
                &MavenCoordinate::parse(request.coordinate())?,
            );
            context.assert_allowed_input(&path)?;
            let size = u64::try_from(request.bytes())?;
            acquire_named_frozen_download_verified(
                context.plan.cache_owner.as_deref(),
                &context.cancellation_token,
                &resolver.client,
                request.exact_url(),
                &path,
                size,
                |bytes| verify_named_supplement_bytes(bytes, request.sha256(), size),
                || context.plan.before_named_acquisition(),
            )
        },
        |request| {
            context.bail_if_cancelled()?;
            let path = if let Some(relative) = request.library_relative_path() {
                context.plan.minecraft_libraries_dir.join(relative)
            } else {
                let minecraft = &context.plan.minecraft;
                let name = if request.url() == minecraft.client_jar_url {
                    "client.jar"
                } else if request.url() == minecraft.server_jar_url {
                    "server.jar"
                } else if Some(request.url()) == minecraft.client_mappings_url.as_deref() {
                    "client.txt"
                } else if Some(request.url()) == minecraft.server_mappings_url.as_deref() {
                    "server.txt"
                } else {
                    eyre::bail!("NFRT Minecraft request has no exact compile role");
                };
                context.plan.minecraft_version_cache_dir.join(name)
            };
            context.assert_allowed_input(&path)?;
            acquire_named_frozen_download(
                context.plan.cache_owner.as_deref(),
                &context.cancellation_token,
                &resolver.client,
                request.url(),
                &path,
                request.expected_hash(),
                request.expected_bytes(),
                Some(request.expected_bytes()),
                || context.plan.before_named_acquisition(),
            )
        },
    )?;
    context.plan.recheck_named_sdk()?;
    acquired.host = context.plan.host.clone();
    acquired.with_java_trust(trust)
}

fn verify_named_supplement_bytes(
    bytes: &[u8],
    expected_sha256: &str,
    expected_size: u64,
) -> eyre::Result<()> {
    eyre::ensure!(
        expected_sha256.len() == 64
            && expected_sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "named supplement requires a complete lowercase SHA-256 pin"
    );
    eyre::ensure!(
        u64::try_from(bytes.len())? == expected_size,
        "named supplement size mismatch; no repair performed"
    );
    eyre::ensure!(
        source_projection::provenance::sha256(bytes) == format!("sha256:{expected_sha256}"),
        "named supplement SHA-256 mismatch; no repair performed"
    );
    Ok(())
}

#[cfg(any(windows, target_os = "linux"))]
pub(in crate::jar_build::engine) fn execute_named_neoform_compile(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
    started: Instant,
) -> eyre::Result<()> {
    with_named_neoform_compile_context(context, |consumer| {
        execute_project_build(consumer, target, started)
    })
}

/// Prepares only the NeoForm+NeoForge `classes.jar` for compilation/test/run/packaging,
/// preferring the binary-first Rust+pinned-tool pipeline and leaving source decompilation
/// (`Vineflower`) strictly lazy for [`with_named_neoform_context`].
#[cfg(any(windows, target_os = "linux"))]
#[expect(
    clippy::too_many_lines,
    reason = "Keep immutable profile, binary cache, historical cache, and fresh binary-first production lifetimes visible in one function."
)]
pub(in crate::jar_build::engine) fn with_named_neoform_compile_context<T>(
    context: &ExecutionContext<'_>,
    consume: impl FnOnce(&ExecutionContext<'_>) -> eyre::Result<T>,
) -> eyre::Result<T> {
    const AT: &str = "src/main/resources/META-INF/accesstransformer.cfg";
    let source = NeoformCompileSource::from_plan(context.plan)?;
    let project = source.owner();
    let prepared = acquire_named_neoform_inputs(context, &source)?;
    let java = &context.plan.java;
    let selected = jdk::ResolvedJava {
        executable: fs::canonicalize(&java.executable)?,
        home: java.home.as_ref().map(fs::canonicalize).transpose()?,
        version_output: java.version_output.clone(),
        major_version: java.major_version,
        selection: java.selection.clone(),
        pin_url: java.pin_url.clone(),
        pin_sha512: java.pin_sha512.clone(),
    };
    let cache_root = context
        .plan
        .derived_cache_root
        .as_ref()
        .unwrap_or(&context.plan.common_cache_dir);
    #[cfg(windows)]
    let sdk_home = selected
        .home
        .as_deref()
        .ok_or_else(|| eyre::eyre!("NeoForm needs the selected JDK home"))?;
    #[cfg(windows)]
    let mut sdk = context.plan.host.sdk_digest_inventories.with_inventory(
        cache_root,
        sdk_home,
        selected.major_version,
        &context.cancellation_token,
        |inventory| {
            source_projection::nfrt_tool_sdk::NfrtToolSdk::capture_with(
                &selected,
                &prepared,
                |path, file, bytes| {
                    let digest =
                        inventory.digest(path, file, bytes, &context.cancellation_token)?;
                    Ok(format!("sha256:{:x}", Output::<sha2::Sha256>::from(digest)))
                },
            )
        },
    )?;
    #[cfg(target_os = "linux")]
    let mut sdk = source_projection::nfrt_tool_sdk::NfrtToolSdk::capture(&selected, &prepared)?;

    let profile_key = if context.plan.derived_cache_root.is_some() {
        None
    } else {
        derived_toolchain_cache::key(project, &prepared, &mut sdk)
            .ok()
            .flatten()
    };
    if let Some(profile) = profile_key
        .as_ref()
        .filter(|_| !context.plan.refresh)
        .and_then(derived_toolchain_cache::lookup)
    {
        project.recheck_source()?;
        sdk.recheck()?;
        let mut consumer = ExecutionContext::new(context.plan, context.cancellation_token.clone())?;
        consumer.held_neoform_compile_jar = Some(&profile.classes);
        consumer.immutable_neoform_profile = true;
        let result = consume(&consumer);
        project.recheck_source()?;
        sdk.recheck()?;
        return result;
    }

    let mut execution_image = None;
    if cfg!(windows) || (cfg!(target_os = "linux") && context.plan.derived_cache_root.is_some()) {
        #[cfg(windows)]
        let captured = context.plan.host.sdk_digest_inventories.with_inventory(
            cache_root,
            sdk_home,
            selected.major_version,
            &context.cancellation_token,
            |inventory| LocalDependencyImage::capture(&sdk, &context.cancellation_token, inventory),
        );
        #[cfg(target_os = "linux")]
        let captured = LocalDependencyImage::capture(&sdk, &context.cancellation_token);
        match captured {
            Ok(image) => execution_image = Some(image),
            Err(error) => {
                context.bail_if_cancelled()?;
                #[cfg(target_os = "linux")]
                return Err(error.wrap_err("Linux explicit-root SDK image could not be bound"));
                #[cfg(windows)]
                tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Selected SDK image unavailable; using fresh binary NeoForm execution without local dependency reuse");
            }
        }
    }

    let selected_at = if project.project().receipt().files.contains_key(AT) {
        Some(project.project().selected_input(AT)?)
    } else {
        None
    };
    let selected_at_bytes = selected_at
        .as_ref()
        .map(crate::source_projection::catalog_owned_project::CatalogOwnedInput::output_bytes);

    let key = if let Some(image) = &execution_image
        && environment_allows_reuse(&context.plan.host)
    {
        LocalDependencyKey::from_prepared(
            &prepared,
            sdk.identity(),
            image.identity(),
            selected_at_bytes,
        )
        .ok()
    } else {
        None
    };

    let mut binary_cache = key.as_ref().and_then(|key| {
        BinaryNeoformCache::begin(
            &context.plan.host,
            &cache_root.join(BINARY_NEOFORM_CACHE_DIRECTORY),
            key.clone(),
            &context.cancellation_token,
        )
        .ok()
    });

    let force_binary = context
        .plan
        .host
        .value("SFM_NEOFORM_FORCE_BINARY")
        .and_then(|value| value.into_string().ok());
    let force_binary_fresh = force_binary
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case("fresh"));
    let skip_historical_fallback = force_binary_fresh
        || force_binary
            .as_deref()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

    // 1. Check fast binary-first compile cache first.
    if !context.plan.refresh
        && !force_binary_fresh
        && let Some(cache) = &mut binary_cache
        && let Some(classes_path) = cache.lookup(&context.cancellation_token)?
    {
        return finish_binary_neoform_consumer(
            context,
            project,
            &mut sdk,
            execution_image.as_ref(),
            &classes_path,
            consume,
        );
    }

    // 2. If a full historical local-dependencies-v1 entry already exists on disk, reuse its classes.jar.
    if !context.plan.refresh
        && !skip_historical_fallback
        && let Some(key) = &key
    {
        let full_root = cache_root.join(NEOFORM_CACHE_DIRECTORY);
        let full_pointer = full_root.join(key.directory_name()).join("current.json");
        if full_pointer.is_file()
            && let Ok(mut full_cache) = NamedDependencyCache::begin(
                &context.plan.host,
                &full_root,
                key.clone(),
                &context.cancellation_token,
            )
            && let Ok(Some((classes_path, _sources))) =
                full_cache.lookup(&prepared, &context.cancellation_token)
        {
            full_cache.release_producer();
            if let Some(cache) = &mut binary_cache {
                cache.release_producer();
            }
            return finish_binary_neoform_consumer(
                context,
                project,
                &mut sdk,
                execution_image.as_ref(),
                &classes_path,
                consume,
            );
        }
    }

    // 3. Cold miss or --refresh: produce classes.jar via the fast binary-first pipeline.
    let classes_bytes = produce_binary_neoform_classes_jar(
        &prepared,
        &mut sdk,
        &context.plan.minecraft,
        selected_at_bytes,
        &context.cancellation_token,
    )?;

    let ephemeral_dir;
    let classes_path = if let Some(cache) = &mut binary_cache {
        match cache.publish(&classes_bytes) {
            Ok(path) => path,
            Err(error) => {
                tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Binary NeoForm cache publish failed; holding ephemeral classes.jar for this invocation");
                cache.release_producer();
                ephemeral_dir = tempfile::tempdir()?;
                let path = ephemeral_dir.path().join("classes.jar");
                fs::write(&path, &classes_bytes)?;
                path
            }
        }
    } else {
        ephemeral_dir = tempfile::tempdir()?;
        let path = ephemeral_dir.path().join("classes.jar");
        fs::write(&path, &classes_bytes)?;
        path
    };

    finish_binary_neoform_consumer(
        context,
        project,
        &mut sdk,
        execution_image.as_ref(),
        &classes_path,
        consume,
    )
}

#[cfg(any(windows, target_os = "linux"))]
fn finish_binary_neoform_consumer<T>(
    context: &ExecutionContext<'_>,
    project: &dyn NfrtProjectOwner,
    sdk: &mut NfrtToolSdk,
    execution_image: Option<&LocalDependencyImage>,
    classes_path: &Path,
    consume: impl FnOnce(&ExecutionContext<'_>) -> eyre::Result<T>,
) -> eyre::Result<T> {
    project.recheck_source()?;
    sdk.recheck()?;
    if let Some(image) = execution_image {
        image.recheck(&context.cancellation_token)?;
    }
    let normal = dunce::simplified(classes_path);
    let mut consumer = ExecutionContext::new(context.plan, context.cancellation_token.clone())?;
    consumer.held_neoform_compile_jar = Some(normal);
    consumer.verify_compilation_outputs = true;
    consumer.compiler_image_identity = execution_image.map(|image| image.identity().to_owned());
    consumer.compiler_image = execution_image;
    let result = consume(&consumer);
    project.recheck_source()?;
    sdk.recheck()?;
    if let Some(image) = execution_image {
        image.recheck(&context.cancellation_token)?;
    }
    result
}

#[cfg(any(windows, target_os = "linux"))]
#[expect(
    clippy::too_many_lines,
    reason = "Keep current source authority, historical/fresh origin and held SDK/output lifetimes visible across both consumer paths."
)]
pub(in crate::jar_build::engine) fn with_named_neoform_context<T>(
    context: &ExecutionContext<'_>,
    consume: impl FnOnce(&ExecutionContext<'_>, &Path, NamedSourceOrigin) -> eyre::Result<T>,
) -> eyre::Result<T> {
    let source = NeoformCompileSource::from_plan(context.plan)?;
    let project = source.owner();
    let prepared = acquire_named_neoform_inputs(context, &source)?;
    let java = &context.plan.java;
    let selected = jdk::ResolvedJava {
        executable: fs::canonicalize(&java.executable)?,
        home: java.home.as_ref().map(fs::canonicalize).transpose()?,
        version_output: java.version_output.clone(),
        major_version: java.major_version,
        selection: java.selection.clone(),
        pin_url: java.pin_url.clone(),
        pin_sha512: java.pin_sha512.clone(),
    };
    #[cfg(windows)]
    let sdk_cache_root = context
        .plan
        .derived_cache_root
        .as_ref()
        .unwrap_or(&context.plan.common_cache_dir);
    #[cfg(windows)]
    let sdk_home = selected
        .home
        .as_deref()
        .ok_or_else(|| eyre::eyre!("NeoForm needs the selected JDK home"))?;
    #[cfg(windows)]
    let mut sdk = context.plan.host.sdk_digest_inventories.with_inventory(
        sdk_cache_root,
        sdk_home,
        selected.major_version,
        &context.cancellation_token,
        |inventory| {
            source_projection::nfrt_tool_sdk::NfrtToolSdk::capture_with(
                &selected,
                &prepared,
                |path, file, bytes| {
                    let digest =
                        inventory.digest(path, file, bytes, &context.cancellation_token)?;
                    Ok(format!("sha256:{:x}", Output::<sha2::Sha256>::from(digest)))
                },
            )
        },
    )?;
    #[cfg(target_os = "linux")]
    let mut sdk = source_projection::nfrt_tool_sdk::NfrtToolSdk::capture(&selected, &prepared)?;
    let profile_key = if context.plan.derived_cache_root.is_some() {
        None
    } else {
        match derived_toolchain_cache::key(project, &prepared, &mut sdk) {
            Ok(key) => key,
            Err(error) => {
                tracing::warn!(target: ENGINE_TRACE_TARGET,
                    "Derived toolchain key unavailable: {error:#}; using fresh owned execution"
                );
                None
            }
        }
    };
    if let Some(profile) = profile_key
        .as_ref()
        .filter(|_| !context.plan.refresh)
        .and_then(derived_toolchain_cache::lookup)
    {
        project.recheck_source()?;
        sdk.recheck()?;
        let mut consumer = ExecutionContext::new(context.plan, context.cancellation_token.clone())?;
        consumer.held_neoform_compile_jar = Some(&profile.classes);
        consumer.immutable_neoform_profile = true;
        let result = consume(
            &consumer,
            &profile.sources,
            NamedSourceOrigin::ImmutableProfile,
        );
        project.recheck_source()?;
        sdk.recheck()?;
        return result;
    }
    // A separate trusted-local historical dependency cache never enables NFRT
    // inherited restoration or turns historical output into fresh execution.
    let mut cache = None;
    let mut execution_image = None;
    if cfg!(windows) || (cfg!(target_os = "linux") && context.plan.derived_cache_root.is_some()) {
        #[cfg(windows)]
        let captured = context.plan.host.sdk_digest_inventories.with_inventory(
            sdk_cache_root,
            sdk_home,
            selected.major_version,
            &context.cancellation_token,
            |inventory| LocalDependencyImage::capture(&sdk, &context.cancellation_token, inventory),
        );
        #[cfg(target_os = "linux")]
        let captured = LocalDependencyImage::capture(&sdk, &context.cancellation_token);
        match captured {
            Ok(image) => execution_image = Some(image),
            Err(error) => {
                context.bail_if_cancelled()?;
                #[cfg(target_os = "linux")]
                return Err(error.wrap_err("Linux explicit-root SDK image could not be bound"));
                #[cfg(windows)]
                tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Selected SDK image unavailable; using fresh owned execution without local dependency reuse");
            }
        }
    }
    if let Some(image) = &execution_image
        && environment_allows_reuse(&context.plan.host)
    {
        let attempt = (|| -> eyre::Result<_> {
            const AT: &str = "src/main/resources/META-INF/accesstransformer.cfg";
            let selected_at = if project.project().receipt().files.contains_key(AT) {
                Some(project.project().selected_input(AT)?)
            } else {
                None
            };
            let key = LocalDependencyKey::from_prepared(
                &prepared,
                sdk.identity(),
                image.identity(),
                selected_at.as_ref().map(crate::source_projection::catalog_owned_project::CatalogOwnedInput::output_bytes),
            )?;
            let cache = NamedDependencyCache::begin(
                &context.plan.host,
                &context
                    .plan
                    .derived_cache_root
                    .as_ref()
                    .unwrap_or(&context.plan.common_cache_dir)
                    .join(NEOFORM_CACHE_DIRECTORY),
                key,
                &context.cancellation_token,
            )?;
            Ok(cache)
        })();
        match attempt {
            Ok(prepared_cache) => cache = Some(prepared_cache),
            Err(error) => {
                context.bail_if_cancelled()?;
                #[cfg(target_os = "linux")]
                return Err(error
                    .wrap_err("Linux explicit-root cache ownership/producer lease unavailable"));
                #[cfg(windows)]
                tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Local dependency cache unavailable; preserving it and using fresh owned execution");
            }
        }
    }
    if !context.plan.refresh
        && let Some(cache) = &mut cache
        && let Some((classes, sources)) = cache.lookup(&prepared, &context.cancellation_token)?
    {
        project.recheck_source()?;
        sdk.recheck()?;
        if let Some(image) = &execution_image {
            image.recheck(&context.cancellation_token)?;
        }
        cache.release_producer();
        let mut consumer = ExecutionContext::new(context.plan, context.cancellation_token.clone())?;
        consumer.held_neoform_compile_jar = Some(&classes);
        // Dependency origin does not authorize existence-only project hits.
        // The separate project-output manifest policy verifies those bytes.
        consumer.verify_compilation_outputs = true;
        consumer.compiler_image_identity = execution_image
            .as_ref()
            .map(|image| image.identity().to_owned());
        consumer.compiler_image = execution_image.as_ref();
        #[cfg(target_os = "linux")]
        bind_linux_dependency_consumer(&mut consumer, Some(cache), &prepared);
        let result = consume(&consumer, &sources, NamedSourceOrigin::HistoricalLocalCache);
        #[cfg(target_os = "linux")]
        cache.recheck(&context.cancellation_token)?;
        project.recheck_source()?;
        sdk.recheck()?;
        if let Some(image) = &execution_image {
            image.recheck(&context.cancellation_token)?;
        }
        return result;
    }
    let result = nfrt_owned_host::with_owned_compiler_inputs(
        project,
        &prepared,
        &mut sdk,
        &context.cancellation_token,
        context.plan.derived_cache_root.as_deref(),
        profile_key,
        |classes, sources, receipts| {
            if let Some(image) = &execution_image {
                image.recheck(&context.cancellation_token)?;
            }
            let mut publication = None;
            if let Some(cache) = &mut cache {
                match cache.publish_verified(
                    &prepared,
                    classes,
                    sources,
                    receipts,
                    &context.cancellation_token,
                ) {
                    Ok(Some(proof)) => {
                        publication = Some(proof);
                        tracing::info!(target: ENGINE_TRACE_TARGET,
                            "Fresh NeoForm dependency outputs have a verified durable cache entry"
                        );
                    }
                    Ok(None) => tracing::info!(target: ENGINE_TRACE_TARGET,
                        "Local dependency publication declined; retaining fresh inputs"
                    ),
                    Err(error) => {
                        context.bail_if_cancelled()?;
                        #[cfg(target_os = "linux")]
                        return Err(error.wrap_err(
                            "Linux dependency publication failed; fresh evidence retained",
                        ));
                        #[cfg(windows)]
                        tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Local dependency publication failed; retained evidence and using the successful fresh inputs");
                    }
                }
                cache.release_producer();
            }
            context.bail_if_cancelled()?;
            #[cfg(target_os = "linux")]
            let durable = if publication.is_some() {
                cache
                    .as_ref()
                    .map(|cache| cache.paths(&context.cancellation_token))
                    .transpose()?
            } else {
                None
            };
            #[cfg(target_os = "linux")]
            let (classes, sources) = durable
                .as_ref()
                .map_or((classes, sources), |(classes, sources)| {
                    (classes.as_path(), sources.as_path())
                });
            let normal = dunce::simplified(classes);
            eyre::ensure!(
                fs::canonicalize(normal)? == fs::canonicalize(classes)?,
                "NeoForm compiler classpath spelling changed its held file"
            );
            let mut consumer =
                ExecutionContext::new(context.plan, context.cancellation_token.clone())?;
            consumer.held_neoform_compile_jar = Some(normal);
            consumer.verify_compilation_outputs = true;
            consumer.compiler_image_identity = execution_image
                .as_ref()
                .map(|image| image.identity().to_owned());
            consumer.compiler_image = execution_image.as_ref();
            #[cfg(target_os = "linux")]
            bind_linux_dependency_consumer(&mut consumer, cache.as_ref(), &prepared);
            let result = consume(&consumer, sources, NamedSourceOrigin::FreshOwnedExecution);
            #[cfg(target_os = "linux")]
            if let Some(cache) = &cache {
                cache.recheck(&context.cancellation_token)?;
            }
            let value = result?;
            if let Some(image) = &execution_image {
                image.recheck(&context.cancellation_token)?;
            }
            Ok((value, publication))
        },
    );
    if let Some(image) = &execution_image {
        image.recheck(&context.cancellation_token)?;
    }
    result
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(in crate::jar_build::engine) fn with_named_neoform_compile_context<T>(
    _: &ExecutionContext<'_>,
    _: impl FnOnce(&ExecutionContext<'_>) -> eyre::Result<T>,
) -> eyre::Result<T> {
    eyre::bail!("named NeoForm launch requires the Windows held-input adapter")
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(in crate::jar_build::engine) fn with_named_neoform_context<T>(
    _: &ExecutionContext<'_>,
    _: impl FnOnce(&ExecutionContext<'_>, &Path, NamedSourceOrigin) -> eyre::Result<T>,
) -> eyre::Result<T> {
    eyre::bail!("named NeoForm launch requires the Windows held-input adapter")
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(in crate::jar_build::engine) fn execute_named_neoform_compile(
    _: &ExecutionContext<'_>,
    _: BuildTarget,
    _: Instant,
) -> eyre::Result<()> {
    eyre::bail!("named NeoForm compile requires the Windows held-input adapter")
}

#[cfg(all(test, windows))]
mod named_neoform_compile_tests {
    use super::*;

    #[test]
    fn complete_supplement_sha256_is_verified_without_legacy_hash_truncation() -> eyre::Result<()> {
        const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        verify_named_supplement_bytes(b"abc", ABC_SHA256, 3)?;
        assert!(verify_named_supplement_bytes(b"abd", ABC_SHA256, 3).is_err());
        assert!(verify_named_supplement_bytes(b"abc", ABC_SHA256, 4).is_err());
        assert!(verify_named_supplement_bytes(b"abc", &ABC_SHA256[..40], 3).is_err());
        assert!(verify_named_supplement_bytes(b"abc", &ABC_SHA256.to_uppercase(), 3).is_err());
        let mut changed_tail = ABC_SHA256.to_owned();
        changed_tail.replace_range(63..64, "0");
        assert!(verify_named_supplement_bytes(b"abc", &changed_tail, 3).is_err());
        Ok(())
    }

    #[test]
    fn supplement_cache_hit_verifies_full_pin_without_network_or_repair() -> eyre::Result<()> {
        const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("supplement.jar");
        fs::write(&path, b"abc")?;
        let client = Client::builder().build()?;
        let token = CancellationToken::new();
        let acquire = |digest| {
            acquire_named_frozen_download_verified(
                None,
                &token,
                &client,
                "https://never-contact.invalid/tool.jar",
                &path,
                3,
                |bytes| verify_named_supplement_bytes(bytes, digest, 3),
                || {
                    eyre::bail!("fixture forbids missing-file acquisition effects");
                },
            )
        };
        assert_eq!(acquire(SHA256)?, b"abc");
        let mut changed_tail = SHA256.to_owned();
        changed_tail.replace_range(63..64, "0");
        drop(acquire(&changed_tail).unwrap_err());
        assert_eq!(fs::read(&path)?, b"abc");
        Ok(())
    }

    #[test]
    fn named_neoform_package_copy_is_exact_and_refuses_existing_output() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let input = directory.path().join("dev.jar");
        let output = directory.path().join("mod.jar");
        fs::write(&input, b"bounded package fixture")?;
        copy_named_neoform_package(&input, &output)?;
        assert_eq!(fs::read(&input)?, fs::read(&output)?);
        assert!(copy_named_neoform_package(&input, &output).is_err());
        assert_eq!(fs::read(&output)?, b"bounded package fixture");
        Ok(())
    }

    #[test]
    fn exact_neoform_release_package_uses_published_manifest_title() -> eyre::Result<()> {
        for (target, title) in [
            ("1.20.2", "sfm-1.20.2"),
            ("1.20.3", "sfm-1.20.3"),
            ("1.20.4", "sfm-1.20.4"),
            ("1.21.0", "sfm-1.21.0"),
            ("1.21.1", "sfm-1.21.1"),
            ("26.1.2", "sfm-26.1.2"),
        ] {
            assert_eq!(catalog_release_implementation_title(target)?, title);
            assert!(!stage_synthesized_antlr_grammar_resources(Some(
                CatalogReleasePackagingPolicy {
                    implementation_title: title,
                }
            )));
        }
        drop(catalog_release_implementation_title("1.21").unwrap_err());
        drop(catalog_release_implementation_title("unknown").unwrap_err());
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn bind_linux_dependency_consumer<'a>(
    consumer: &mut ExecutionContext<'a>,
    cache: Option<&'a NamedDependencyCache>,
    prepared: &'a PreparedNfrtInvocationInput,
) {
    consumer.held_linux_dependencies = cache;
    consumer.held_linux_prepared = Some(prepared);
    if let Some(cache) = cache {
        consumer.compiler_image_identity = Some(cache.compiler_identity());
    }
}
