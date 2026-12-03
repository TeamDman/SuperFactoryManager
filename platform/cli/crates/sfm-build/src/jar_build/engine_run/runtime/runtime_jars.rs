use super::super::build_execution::execution_context::ExecutionContext;
use super::runtime_artifact_freshness::RuntimeArtifactFreshness;
use crate::artifact_lock::ArtifactLock;
use crate::jar_build::ArtifactId;
use crate::jar_build::RunKind;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::atomic_write_file_in_parent;
use crate::jar_build::engine::download_to_path;
#[cfg(windows)]
use crate::jar_build::engine::forge_preparation_cache;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::loader_dev_compile_jar;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::engine::neoforge_requires_split_runtime;
use crate::jar_build::engine::required_property;
use crate::jar_build::engine::write_client_extra_jar;
use crate::jar_build::engine::write_run_forge_dev_jar;
use crate::jar_build::engine::write_run_neoforge_dev_jar;
use crate::jar_build::engine::write_run_neoforge_minecraft_dev_jar;
use crate::jar_build::engine::write_runtime_mcp_csv_mappings;
use crate::jar_build::engine::write_srg_to_named_mapping_file;
use eyre::Context as _;
use reqwest::blocking::Client;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::env;
use std::fs;
use std::io;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

// A path and its input marker alone do not establish that a retained runtime
// derivative still contains the bytes produced for those inputs.
fn run_jar_current(output: &Path, input_state: &str, refresh: bool) -> eyre::Result<bool> {
    if refresh || !output.is_file() {
        return Ok(false);
    }
    let recorded_input = match fs::read_to_string(output.with_extension("inputs.sha1")) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if recorded_input != input_state {
        return Ok(false);
    }
    let expected = match fs::read_to_string(output.with_extension("output.blake3")) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let actual = ContentHash::from_path(output, ContentHashAlgorithm::Blake3)?;
    Ok(expected.trim() == actual.to_string())
}

fn record_run_jar(output: &Path, input_state: &str) -> eyre::Result<()> {
    let digest = ContentHash::from_path(output, ContentHashAlgorithm::Blake3)?.to_string();
    atomic_write_file_in_parent(
        &output.with_extension("output.blake3"),
        ".run-jar-digest-",
        |file| {
            file.write_all(digest.as_bytes())?;
            Ok(())
        },
    )?;
    atomic_write_file_in_parent(
        &output.with_extension("inputs.sha1"),
        ".run-jar-inputs-",
        |file| {
            file.write_all(input_state.as_bytes())?;
            Ok(())
        },
    )?;
    Ok(())
}

fn ensure_cached_runtime_artifact(
    context: &ExecutionContext<'_>,
    output: &Path,
    lock_extension: &str,
    label: &str,
    freshness: RuntimeArtifactFreshness<'_>,
    produce: impl FnOnce() -> eyre::Result<()>,
) -> eyre::Result<()> {
    let current = || match freshness {
        RuntimeArtifactFreshness::RecordedInputs(inputs) => {
            run_jar_current(output, inputs, context.plan.refresh)
        }
        _ if context.plan.refresh => Ok(false),
        RuntimeArtifactFreshness::File => Ok(output.is_file()),
        RuntimeArtifactFreshness::DirectoryFiles(names) => {
            Ok(names.iter().all(|name| output.join(name).is_file()))
        }
    };
    if current()? {
        return Ok(());
    }
    let _ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
        context.plan.cache_owner.as_deref(),
        output,
        &context.cancellation_token,
    )?;
    let _lock = ArtifactLock::acquire_with_cancellation(
        output.with_extension(lock_extension),
        format!("{label} {}", output.display()),
        context.cancellation_token.clone(),
    )?;
    if !current()? {
        produce()?;
        if let RuntimeArtifactFreshness::RecordedInputs(inputs) = freshness {
            // The producer has published the file. Hash it once while holding its lock.
            record_run_jar(output, inputs)?;
        }
    }
    Ok(())
}

fn short_runtime_cache_key(state: &str) -> String {
    let digest =
        ContentHash::from_bytes(state.as_bytes(), ContentHashAlgorithm::Blake3).to_string();
    let hex = digest.strip_prefix("blake3:").unwrap_or(&digest);
    hex.chars().take(16).collect()
}

fn run_jar_platform_identity(context: &ExecutionContext<'_>) -> String {
    format!(
        "mc={}\nloader={:?}\nuserdev={}\njdk={}\nos={}\narch={}\n",
        context.plan.minecraft_version,
        context.plan.loader_toolchain.kind,
        context.plan.loader_toolchain.userdev_coordinate,
        context.plan.java.version_output,
        env::consts::OS,
        env::consts::ARCH
    )
}

fn build_split_neoforge_runtime(
    context: &ExecutionContext<'_>,
    input: &Path,
    universal: &Path,
    neoforge_version: &str,
    shared_runtime_dir: &Path,
) -> eyre::Result<Vec<PathBuf>> {
    let minecraft_input_state = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "ensure_run_neoforge_hash_split_runtime_inputs",
            input = %input.display(),
            universal = %universal.display()
        )
        .entered();
        format!(
            "{}\n{}\nsplit-minecraft-v3\n{}",
            ContentHash::from_path(input, ContentHashAlgorithm::Blake3)?,
            ContentHash::from_path(universal, ContentHashAlgorithm::Blake3)?,
            run_jar_platform_identity(context)
        )
    };
    let state_key = short_runtime_cache_key(&minecraft_input_state);
    let minecraft_output =
        shared_runtime_dir.join(format!("minecraft-{neoforge_version}-{state_key}.jar"));
    ensure_cached_runtime_artifact(
        context,
        &minecraft_output,
        "jar.lock",
        "NeoForge split runtime jar",
        RuntimeArtifactFreshness::RecordedInputs(&minecraft_input_state),
        || {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                "ensure_run_neoforge_write_split_minecraft_jar",
                output = %minecraft_output.display()
            )
            .entered();
            write_run_neoforge_minecraft_dev_jar(input, universal, &minecraft_output)?;
            Ok(())
        },
    )?;
    Ok(vec![minecraft_output, universal.to_owned()])
}

pub(super) fn ensure_run_neoforge_dev_jars(
    context: &ExecutionContext<'_>,
    kind: RunKind,
) -> eyre::Result<Vec<PathBuf>> {
    let _span =
        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "ensure_run_neoforge_dev_jars", kind = %kind.command_name()).entered();
    let input = loader_dev_compile_jar(context)?;
    if !input.is_file() {
        eyre::bail!(
            "{} requires the Rust-owned NeoForm dev jar first: {}",
            kind.command_name(),
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;
    let neoforge_universal = context.artifact(ArtifactId::from("neoforge-universal"))?;
    context.assert_allowed_input(&neoforge_universal.cache_path)?;
    let neoforge_version = required_property(&context.plan.properties, "neo_version")?;
    let requires_split_runtime = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "ensure_run_neoforge_check_split_runtime",
            universal = %neoforge_universal.cache_path.display()
        )
        .entered();
        neoforge_requires_split_runtime(&neoforge_universal.cache_path)?
    };
    let shared_runtime_dir = context
        .plan
        .common_cache_dir
        .join("neoforge-runtime")
        .join(format!(
            "{}-{neoforge_version}",
            context.plan.minecraft_version
        ));
    if requires_split_runtime {
        return build_split_neoforge_runtime(
            context,
            &input,
            &neoforge_universal.cache_path,
            neoforge_version,
            &shared_runtime_dir,
        );
    }

    let input_state = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "ensure_run_neoforge_hash_runtime_inputs",
            input = %input.display(),
            universal = %neoforge_universal.cache_path.display()
        )
        .entered();
        format!(
            "{}\n{}\nneoforge-run-v1\n{}",
            ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?,
            ContentHash::from_path(&neoforge_universal.cache_path, ContentHashAlgorithm::Blake3)?,
            run_jar_platform_identity(context)
        )
    };
    let state_key = short_runtime_cache_key(&input_state);
    let output = shared_runtime_dir.join(format!("neoforge-{neoforge_version}-{state_key}.jar"));
    ensure_cached_runtime_artifact(
        context,
        &output,
        "jar.lock",
        "NeoForge runtime jar",
        RuntimeArtifactFreshness::RecordedInputs(&input_state),
        || {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                "ensure_run_neoforge_write_runtime_jar",
                output = %output.display()
            )
            .entered();
            write_run_neoforge_dev_jar(&input, &neoforge_universal.cache_path, &output)?;
            Ok(())
        },
    )?;
    Ok(vec![output])
}

pub(super) fn ensure_run_forge_dev_jar(context: &ExecutionContext<'_>) -> eyre::Result<PathBuf> {
    let _span =
        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "ensure_run_forge_dev_jar").entered();
    let forge_version = required_property(&context.plan.properties, "neo_version")?;
    #[cfg(target_os = "linux")]
    linux_forge_cache::reopen_for_consumer(context)?;
    #[cfg(windows)]
    let held = forge_preparation_cache::hold_dev_jar_for_run(context)?;
    #[cfg(windows)]
    let input = match held.as_ref() {
        Some(held) => held.path().to_path_buf(),
        None => loader_dev_compile_jar(context)?,
    };
    #[cfg(not(windows))]
    let input = loader_dev_compile_jar(context)?;
    if !input.is_file() {
        eyre::bail!(
            "Forge userdev launch requires the Rust-owned mapped dev compile jar first: {}",
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;
    let forge_universal = context.artifact(ArtifactId::from("forge-universal"))?;
    context.assert_allowed_input(&forge_universal.cache_path)?;

    let input_state = format!(
        "{}\n{}\nforge-run-v1\n{}",
        ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?,
        ContentHash::from_path(&forge_universal.cache_path, ContentHashAlgorithm::Blake3)?,
        run_jar_platform_identity(context)
    );
    let state_key = short_runtime_cache_key(&input_state);
    let output = context
        .plan
        .common_cache_dir
        .join("forge-runtime")
        .join(format!(
            "{}-{forge_version}",
            context.plan.minecraft_version
        ))
        .join(format!(
            "forge-{}-{forge_version}-{state_key}-dev-compile.jar",
            context.plan.minecraft_version
        ));
    ensure_cached_runtime_artifact(
        context,
        &output,
        "jar.lock",
        "Forge runtime dev jar",
        RuntimeArtifactFreshness::RecordedInputs(&input_state),
        || {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                "ensure_run_forge_write_dev_jar",
                input = %input.display(),
                output = %output.display()
            )
            .entered();
            write_run_forge_dev_jar(&input, &forge_universal.cache_path, &output)?;
            context.recheck_compiler_image()?;
            Ok(())
        },
    )?;
    context.recheck_compiler_image()?;
    Ok(output)
}

pub(in crate::jar_build::engine::engine_run) fn ensure_client_extra_jar(
    context: &ExecutionContext<'_>,
) -> eyre::Result<PathBuf> {
    let _span =
        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "ensure_client_extra_jar").entered();
    let client_jar = context.plan.minecraft_version_cache_dir.join("client.jar");
    if !client_jar.is_file() {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "ensure_client_extra_download_client_jar",
            output = %client_jar.display()
        )
        .entered();
        let client = Client::builder()
            .user_agent("sfm-propagate-changes/no-gradle-toolchain")
            .build()
            .wrap_err("Failed to create HTTP client")?;
        download_to_path(
            context.plan.cache_owner.as_deref(),
            &context.cancellation_token,
            &client,
            &context.plan.minecraft.client_jar_url,
            &client_jar,
        )?;
    }
    context.assert_allowed_input(&client_jar)?;

    let output = context
        .plan
        .minecraft_version_cache_dir
        .join("client-extra.jar");
    ensure_cached_runtime_artifact(
        context,
        &output,
        "jar.lock",
        "client-extra jar",
        RuntimeArtifactFreshness::File,
        || {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                "ensure_client_extra_write_jar",
                input = %client_jar.display(),
                output = %output.display()
            )
            .entered();
            write_client_extra_jar(&client_jar, &output)?;
            Ok(())
        },
    )?;
    Ok(output)
}

pub(super) fn ensure_runtime_mcp_csv_mappings(
    context: &ExecutionContext<'_>,
) -> eyre::Result<PathBuf> {
    let _span =
        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "ensure_runtime_mcp_csv_mappings")
            .entered();
    let input = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !input.is_file() {
        eyre::bail!(
            "Forge userdev launch requires SRG-to-named mappings first: {}",
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;

    let forge_version = context
        .plan
        .properties
        .get("neo_version")
        .map_or("default", String::as_str);
    let mapping_hash = ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?.to_string();
    let state_key = short_runtime_cache_key(&mapping_hash);
    let output = context
        .plan
        .common_cache_dir
        .join("forge-runtime")
        .join(format!(
            "{}-{forge_version}",
            context.plan.minecraft_version
        ))
        .join(format!("mcp-mappings-{state_key}"));
    ensure_cached_runtime_artifact(
        context,
        &output,
        "lock",
        "Forge runtime MCP CSV mappings",
        RuntimeArtifactFreshness::DirectoryFiles(&["fields.csv", "methods.csv"]),
        || {
            let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
                "ensure_runtime_mcp_write_csv_mappings",
                input = %input.display(),
                output = %output.display()
            )
            .entered();
            write_runtime_mcp_csv_mappings(&input, &output)?;
            context.recheck_compiler_image()?;
            Ok(())
        },
    )?;
    Ok(output)
}

pub(in crate::jar_build::engine) fn ensure_run_refmap_remapping_file(
    context: &ExecutionContext<'_>,
) -> eyre::Result<PathBuf> {
    let input = context.forge_mapping_path("srg_to_official.tsrg")?;
    if !input.is_file() {
        eyre::bail!(
            "Forge userdev launch requires SRG-to-named mappings first: {}",
            input.display()
        );
    }
    context.assert_allowed_input(&input)?;

    let forge_version = context
        .plan
        .properties
        .get("neo_version")
        .map_or("default", String::as_str);
    let mapping_hash = ContentHash::from_path(&input, ContentHashAlgorithm::Blake3)?.to_string();
    let state_key = short_runtime_cache_key(&mapping_hash);
    let output = context
        .plan
        .common_cache_dir
        .join("forge-runtime")
        .join(format!(
            "{}-{forge_version}",
            context.plan.minecraft_version
        ))
        .join(format!("run-refmap-remap-{state_key}.srg"));
    ensure_cached_runtime_artifact(
        context,
        &output,
        "srg.lock",
        "Forge runtime refmap remap",
        RuntimeArtifactFreshness::File,
        || {
            write_srg_to_named_mapping_file(&input, &output)?;
            context.recheck_compiler_image()?;
            Ok(())
        },
    )?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::ContentHash;
    use super::ContentHashAlgorithm;
    use super::ExecutionContext;
    use super::RuntimeArtifactFreshness;
    use super::ensure_cached_runtime_artifact;
    use super::ensure_client_extra_jar;
    use super::ensure_run_forge_dev_jar;
    use super::ensure_run_refmap_remapping_file;
    use super::ensure_runtime_mcp_csv_mappings;
    use super::record_run_jar;
    use super::run_jar_current;
    use crate::artifact_lock::ArtifactLock;
    use crate::cancellation::CancellationToken;
    use crate::jar_build::ArtifactId;
    use crate::jar_build::engine::BuildPlan;
    use crate::jar_build::engine::build_cache_lock_path;
    use crate::jar_build::engine::native_cache_root::NativeCacheRoot;
    use crate::jar_build::engine::tests::minimal_plan_for_paths;
    use std::fs;
    use std::fs::File;
    use std::io::Write as _;
    use std::path::Path;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::Barrier;
    use std::thread;
    use zip::CompressionMethod;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn retained_run_jar_requires_matching_inputs_and_output_bytes() -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let output = temp.path().join("run.jar");
        fs::write(&output, b"original")?;
        assert!(!run_jar_current(&output, "inputs-v1", false)?);
        record_run_jar(&output, "inputs-v1")?;
        assert!(run_jar_current(&output, "inputs-v1", false)?);
        assert!(!run_jar_current(&output, "inputs-v2", false)?);
        assert!(!run_jar_current(&output, "inputs-v1", true)?);
        fs::write(&output, b"changed!")?;
        assert!(!run_jar_current(&output, "inputs-v1", false)?);
        record_run_jar(&output, "inputs-v1")?;
        assert!(run_jar_current(&output, "inputs-v1", false)?);
        Ok(())
    }

    #[test]
    fn cached_runtime_artifact_reuses_legacy_markers_and_refreshes_under_the_existing_lock()
    -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let output = root.join("run.jar");
        let inputs = "upstream-hash\nruntime-v1\n";
        let old_digest = ContentHash::from_bytes(b"original", ContentHashAlgorithm::Blake3);
        fs::write(&output, b"original")?;
        fs::write(output.with_extension("inputs.sha1"), inputs)?;
        fs::write(
            output.with_extension("output.blake3"),
            old_digest.to_string(),
        )?;

        let mut plan = minimal_plan_for_paths();
        plan.minecraft_dir = root;
        plan.refresh = false;
        let cancel = CancellationToken::new();
        let context = ExecutionContext::new(&plan, cancel.clone())?;
        let lock_path = output.with_extension("jar.lock");
        ensure_cached_runtime_artifact(
            &context,
            &output,
            "jar.lock",
            "cached runtime fixture",
            RuntimeArtifactFreshness::RecordedInputs(inputs),
            || Err(eyre::eyre!("a valid legacy artifact must be reused")),
        )?;
        drop(context);

        plan.refresh = true;
        let context = ExecutionContext::new(&plan, cancel)?;
        ensure_cached_runtime_artifact(
            &context,
            &output,
            "jar.lock",
            "cached runtime fixture",
            RuntimeArtifactFreshness::RecordedInputs(inputs),
            || {
                assert!(ArtifactLock::try_acquire(&lock_path, "contending fixture")?.is_none());
                fs::write(&output, b"refreshed")?;
                Ok(())
            },
        )?;
        let new_digest = ContentHash::from_bytes(b"refreshed", ContentHashAlgorithm::Blake3);
        assert_eq!(
            fs::read(output.with_extension("inputs.sha1"))?,
            inputs.as_bytes()
        );
        assert_eq!(
            fs::read_to_string(output.with_extension("output.blake3"))?,
            new_digest.to_string()
        );
        assert_eq!(fs::read(&output)?, b"refreshed");
        Ok(())
    }

    #[test]
    fn concurrent_same_version_projections_share_runtime_artifacts_without_lock_contention()
    -> eyre::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = dunce::canonicalize(temp.path())?;
        let repository = root.join("repo");
        let proj_a = repository.join("platform/minecraft/projections/sfm-4.35.0/mc-1.19.2");
        let proj_b = repository.join("platform/minecraft/projections/sfm-dev/mc-1.19.2");
        let cache_a = proj_a.join("build/sfm-native");
        let cache_b = proj_b.join("build/sfm-native");
        fs::create_dir_all(&cache_a)?;
        fs::create_dir_all(&cache_b)?;

        let shared_root = root.join("shared-user-cache");
        let cancel = CancellationToken::new();
        let owner_a =
            NativeCacheRoot::acquire_for_source(&shared_root, &repository, &proj_a, &cancel)?;
        let owner_b =
            NativeCacheRoot::acquire_for_source(&shared_root, &repository, &proj_b, &cancel)?;
        let common_cache_dir = shared_root.join("minecraft-toolchain");
        let version_dir = common_cache_dir.join("minecraft/versions/1.19.2");
        let maven_dir = common_cache_dir.join("maven");
        fs::create_dir_all(&version_dir)?;
        fs::create_dir_all(&maven_dir)?;

        let forge_universal_path = seed_shared_runtime_fixtures(&version_dir, &maven_dir)?;
        let tsrg_content = b"tsrg2 srg official\ncom/example/Foo com/example/Foo\n\tf_1_ fieldOne\n\tm_1_()V methodOne\n";

        let build_fixture_plan = |minecraft_dir: PathBuf,
                                  cache_dir: PathBuf,
                                  owner: Arc<NativeCacheRoot>|
         -> eyre::Result<BuildPlan> {
            let mut plan = minimal_plan_for_paths();
            plan.worktree_path = Some(repository.clone());
            plan.minecraft_dir = minecraft_dir;
            plan.cache_dir = cache_dir.clone();
            plan.state_dir = cache_dir.join("state");
            plan.common_cache_dir = common_cache_dir.clone();
            plan.maven_cache_dir = maven_dir.clone();
            plan.minecraft_cache_dir = common_cache_dir.join("minecraft");
            plan.minecraft_version_cache_dir = version_dir.clone();
            plan.derived_cache_root = Some(shared_root.clone());
            plan.cache_owner = Some(owner);
            plan.properties
                .insert("neo_version".to_owned(), "43.4.0".to_owned());
            let mut universal_artifact = plan.artifacts[0].clone();
            universal_artifact.id = ArtifactId::from("forge-universal");
            universal_artifact.coordinate =
                Some("net.minecraftforge:forge:1.19.2-43.4.0:universal".to_owned());
            universal_artifact.url = Some("https://example.invalid/forge.jar".to_owned());
            universal_artifact.cache_path = forge_universal_path.clone();
            plan.artifacts = vec![universal_artifact];
            let mapping_dir = cache_dir.join("forge").join("1.19.2").join("mappings");
            fs::create_dir_all(&mapping_dir)?;
            fs::write(mapping_dir.join("srg_to_official.tsrg"), tsrg_content)?;
            let dev_jar = cache_dir
                .join("forge")
                .join("1.19.2")
                .join("classes")
                .join("dev-compile.jar");
            write_runtime_fixture_zip(
                &dev_jar,
                &[("net/minecraft/World.class", b"\xCA\xFE\xBA\xBE")],
            )?;
            Ok(plan)
        };

        let plan_a = build_fixture_plan(proj_a.clone(), cache_a.clone(), owner_a)?;
        let plan_b = build_fixture_plan(proj_b.clone(), cache_b.clone(), owner_b)?;

        // Two different 1.19.2 projections have independent per-projection build locks.
        let lock_a_path = build_cache_lock_path(&plan_a);
        let lock_b_path = build_cache_lock_path(&plan_b);
        assert_ne!(lock_a_path, lock_b_path);
        let _held_a = ArtifactLock::try_acquire(&lock_a_path, "proj_a")?
            .expect("proj_a build lock should acquire cleanly");
        let _held_b = ArtifactLock::try_acquire(&lock_b_path, "proj_b")?
            .expect("proj_b build lock should acquire concurrently without contention");

        // Simultaneously generate shared runtime artifacts from both 1.19.2 projections.
        let barrier = Arc::new(Barrier::new(2));
        let worker_a_barrier = Arc::clone(&barrier);
        let handle_a =
            thread::spawn(move || prepare_fixture_runtime_artifacts(&plan_a, &worker_a_barrier));
        let handle_b = thread::spawn(move || prepare_fixture_runtime_artifacts(&plan_b, &barrier));
        let out_a = handle_a.join().expect("worker A panicked")?;
        let out_b = handle_b.join().expect("worker B panicked")?;

        assert_eq!(
            out_a, out_b,
            "both 1.19.2 projections must share exact runtime artifact paths"
        );
        assert_fixture_runtime_artifacts(out_a, &common_cache_dir, [&cache_a, &cache_b]);
        Ok(())
    }

    fn prepare_fixture_runtime_artifacts(
        plan: &BuildPlan,
        barrier: &Barrier,
    ) -> eyre::Result<(PathBuf, PathBuf, PathBuf, PathBuf)> {
        let ctx = ExecutionContext::new(plan, CancellationToken::new())?;
        barrier.wait();
        let extra = ensure_client_extra_jar(&ctx)?;
        let mcp_csv = ensure_runtime_mcp_csv_mappings(&ctx)?;
        let refmap = ensure_run_refmap_remapping_file(&ctx)?;
        let forge_dev = ensure_run_forge_dev_jar(&ctx)?;
        Ok((extra, mcp_csv, refmap, forge_dev))
    }

    fn assert_fixture_runtime_artifacts(
        (extra, mcp_csv, refmap, forge_dev): (PathBuf, PathBuf, PathBuf, PathBuf),
        common_cache_dir: &Path,
        projection_caches: [&Path; 2],
    ) {
        assert!(extra.starts_with(common_cache_dir) && extra.is_file());
        assert!(
            mcp_csv.starts_with(common_cache_dir)
                && mcp_csv.join("fields.csv").is_file()
                && mcp_csv.join("methods.csv").is_file()
        );
        assert!(refmap.starts_with(common_cache_dir) && refmap.is_file());
        assert!(forge_dev.starts_with(common_cache_dir) && forge_dev.is_file());

        // Per-projection build/sfm-native dirs must NOT contain duplicated runtime JARs or CSVs.
        for cache in projection_caches {
            assert!(!cache.join("run/client-extra.jar").exists());
            assert!(!cache.join("run/mcp-mappings").exists());
            assert!(!cache.join("project/run-refmap-remap.srg").exists());
        }
    }

    fn seed_shared_runtime_fixtures(version_dir: &Path, maven_dir: &Path) -> eyre::Result<PathBuf> {
        // Build minimal valid client.jar, forge-universal.jar, and dev compile jar fixtures.
        write_runtime_fixture_zip(
            &version_dir.join("client.jar"),
            &[
                ("assets/minecraft/lang/en_us.json", b"{}"),
                ("net/minecraft/Dummy.class", b"\xCA\xFE\xBA\xBE"),
            ],
        )?;
        let forge_universal_path = maven_dir
            .join("net/minecraftforge/forge/1.19.2-43.4.0/forge-1.19.2-43.4.0-universal.jar");
        write_runtime_fixture_zip(
            &forge_universal_path,
            &[(
                "META-INF/MANIFEST.MF",
                concat!(
                    "Manifest-Version: 1.0\r\n",
                    "Implementation-Version: 43.4.0\r\n\r\n",
                    "Name: net/minecraftforge/fml/loading/\r\n",
                    "Implementation-Version: 43.4.0\r\n\r\n",
                    "Name: net/minecraftforge/versions/forge/\r\n",
                    "Implementation-Version: 43.4.0\r\n\r\n",
                    "Name: net/minecraftforge/versions/mcp/\r\n",
                    "Implementation-Version: 20220805.130853\r\n\r\n",
                )
                .as_bytes(),
            )],
        )?;
        Ok(forge_universal_path)
    }

    fn write_runtime_fixture_zip(path: &Path, entries: &[(&str, &[u8])]) -> eyre::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = File::create(path)?;
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            writer.start_file(*name, options)?;
            writer.write_all(content)?;
        }
        writer.finish()?;
        Ok(())
    }
}
