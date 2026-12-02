use super::minecraft_library_jar::minecraft_library_jars_from_version_json;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::MinecraftVersionJson;
use crate::jar_build::engine::acquire_authenticated_child_bytes;
use crate::jar_build::engine::engine_mappings_compare_artifacts::download_to_path;
use crate::jar_build::engine::engine_mappings_compare_artifacts::download_to_path_overwrite_with_expected_hash;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_json_file;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_sources::compile_classpath::dedup_paths_preserve_order;
use eyre::Context;
use eyre::Result;
use rayon::iter::IndexedParallelIterator;
use rayon::iter::IntoParallelRefIterator;
use rayon::iter::ParallelIterator;
use reqwest::blocking::Client;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use tracing::instrument;

fn minecraft_library_cfg_entry(library_path: &PathBuf) -> Result<String> {
    // Verify the selected checked library, but keep its original absolute spelling for Java.
    // Windows canonicalization adds \\?\ to long paths; Forge's renamer parses this cfg as
    // Java paths and rejects that prefix even though Java opens the normal long path.
    if !library_path.is_absolute() {
        eyre::bail!(
            "Minecraft library path is not absolute: {}",
            library_path.display()
        );
    }
    let _ = dunce::canonicalize(library_path)
        .wrap_err_with(|| format!("Failed to canonicalize {}", library_path.display()))?;
    Ok(format!("-e={}", library_path.display()))
}
pub(in crate::jar_build::engine) fn write_minecraft_libraries_cfg(
    context: &ExecutionContext<'_>,
    client: &Client,
    output: &Path,
) -> Result<()> {
    let library_paths = resolve_current_minecraft_libraries(context, client)?;
    let mut lines = library_paths
        .iter()
        .map(minecraft_library_cfg_entry)
        .collect::<Result<Vec<_>>>()?;

    context.plan.recheck_named_inputs()?;
    context.bail_if_cancelled()?;
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    lines.sort();
    fs::write(output, format!("{}\n", lines.join("\n")))
        .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    Ok(())
}

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
#[expect(
    clippy::too_many_lines,
    reason = "Authenticated named downloads and unchanged legacy resolution share one cache boundary."
)]
pub(in crate::jar_build::engine) fn resolve_current_minecraft_libraries(
    context: &ExecutionContext<'_>,
    client: &Client,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let mut cached_libraries = {
        let _span =
            tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_current_minecraft_libraries_cache_lock").entered();
        context
            .minecraft_libraries_cache
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Minecraft library cache lock poisoned"))?
    };
    if let Some(libraries) = cached_libraries.as_ref() {
        tracing::debug!(
            target: ENGINE_TRACE_TARGET,
            libraries = libraries.len(),
            "resolve_current_minecraft_libraries cache hit"
        );
        context.plan.recheck_named_inputs()?;
        context.bail_if_cancelled()?;
        return Ok(libraries.clone());
    }

    if let Some(inputs) = &context.plan.minecraft.authenticated_inputs {
        context.plan.recheck_named_inputs()?;
        let mut paths = Vec::new();
        for request in inputs.libraries() {
            if !request.library_allowed_for_target(env::consts::OS, env::consts::ARCH)? {
                continue;
            }
            let relative = request
                .library_relative_path()
                .ok_or_else(|| eyre::eyre!("authenticated library lost its exact path"))?;
            let path = context.plan.minecraft_libraries_dir.join(relative);
            acquire_authenticated_child_bytes(context, client, inputs, request, &path)?;
            paths.push(path);
        }
        let paths = dedup_paths_preserve_order(paths);
        context.plan.recheck_named_inputs()?;
        context.bail_if_cancelled()?;
        *cached_libraries = Some(paths.clone());
        return Ok(paths);
    }
    let version_json: MinecraftVersionJson = {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "resolve_current_minecraft_libraries_read_version_json",
            path = %context.plan.minecraft.version_json.cache_path.display()
        )
        .entered();
        read_json_file(&context.plan.minecraft.version_json.cache_path)?
    };
    let libraries = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_current_minecraft_libraries_select").entered();
        minecraft_library_jars_from_version_json(
            &context.plan.minecraft_libraries_dir,
            &version_json,
        )?
    };

    let library_paths = {
        let _span = tracing::debug_span!(
            target: ENGINE_TRACE_TARGET,
            "resolve_current_minecraft_libraries_download",
            libraries = libraries.len()
        )
        .entered();
        libraries
            .par_iter()
            .enumerate()
            .map(|(index, library)| {
                context.bail_if_cancelled()?;
                let _span = tracing::debug_span!(
                    target: ENGINE_TRACE_TARGET,
                    "resolve_current_minecraft_library",
                    index,
                    path = %library.path.display(),
                    url = %library.url,
                    has_expected_hash = library.sha1.is_some()
                )
                .entered();
                if let Some(expected_hash) = library.sha1.as_ref() {
                    let _span = tracing::debug_span!(
                        target: ENGINE_TRACE_TARGET,
                        "resolve_current_minecraft_library_download_checked",
                        expected_hash = %expected_hash
                    )
                    .entered();
                    download_to_path_overwrite_with_expected_hash(
                        context.plan.cache_owner.as_deref(),
                        &context.cancellation_token,
                        client,
                        &library.url,
                        &library.path,
                        false,
                        expected_hash,
                    )?;
                } else {
                    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_current_minecraft_library_download")
                        .entered();
                    download_to_path(
                        context.plan.cache_owner.as_deref(),
                        &context.cancellation_token,
                        client,
                        &library.url,
                        &library.path,
                    )?;
                }
                {
                    let _span =
                        tracing::debug_span!(target: ENGINE_TRACE_TARGET, "resolve_current_minecraft_library_assert_input")
                            .entered();
                    context.assert_allowed_input(&library.path)?;
                };
                Ok(library.path.clone())
            })
            .collect::<Vec<Result<_>>>()
            .into_iter()
            .collect::<Result<Vec<_>>>()?
    };

    let _span = tracing::debug_span!(
        target: ENGINE_TRACE_TARGET,
        "resolve_current_minecraft_libraries_dedup",
        libraries = library_paths.len()
    )
    .entered();
    let library_paths = dedup_paths_preserve_order(library_paths);
    *cached_libraries = Some(library_paths.clone());
    Ok(library_paths)
}

#[cfg(all(test, windows))]
mod minecraft_library_cfg_long_path_tests {
    use super::minecraft_library_cfg_entry;
    use std::fs;

    #[test]
    fn verified_long_library_keeps_java_compatible_path_spelling() {
        let directory = tempfile::tempdir().unwrap();
        let long_parent = directory.path().join("a".repeat(100)).join("b".repeat(100));
        fs::create_dir_all(&long_parent).unwrap();
        let library = long_parent.join("netty-native-linux-aarch64.jar");
        fs::write(&library, b"checked library").unwrap();
        assert!(library.to_string_lossy().len() > 260);
        assert!(
            dunce::canonicalize(&library)
                .unwrap()
                .to_string_lossy()
                .starts_with(r"\\?\")
        );
        let entry = minecraft_library_cfg_entry(&library).unwrap();
        assert_eq!(entry, format!("-e={}", library.display()));
        assert!(!entry.contains(r"\\?\"));
    }
}
