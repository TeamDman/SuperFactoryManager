use super::build_paths::collect_files_under_cancellable;
use crate::jar_build::dev_stat_hash_cache::DevStatHashCache;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::relative_zip_name;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::project_compile_identity;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_core::hash::ContentHash;
use sfm_core::hash::ContentHashAlgorithm;
use std::path::Path;
use std::path::PathBuf;
use tracing::debug_span;

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    name = "input_fingerprint",
    fields(label, paths = paths.len())
)]
pub(in crate::jar_build::engine) fn input_fingerprint(
    context: &ExecutionContext<'_>,
    label: &str,
    paths: &[PathBuf],
    extras: &[String],
) -> eyre::Result<String> {
    context.bail_if_cancelled()?;
    let mut input = Vec::new();
    input.extend_from_slice(b"sfm-input-fingerprint-v2\n");
    input.extend_from_slice(label.as_bytes());
    input.extend_from_slice(b"\n");
    if context.verify_compilation_outputs
        && (label.starts_with("javac-") || label == "antlr-main")
        && let Some(image) = &context.compiler_image_identity
    {
        input.extend_from_slice(b"compiler-image:");
        input.extend_from_slice(image.as_bytes());
        input.extend_from_slice(b"\n");
    }
    for extra in extras {
        context.bail_if_cancelled()?;
        input.extend_from_slice(b"extra:");
        input.extend_from_slice(extra.as_bytes());
        input.extend_from_slice(b"\n");
    }
    let stat_cache = context.plan.dev_stat_hash_cache();
    let path_inputs = {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "input_fingerprint_paths", label, paths = paths.len()).entered();
        let hashed = paths
            .par_iter()
            .map(|path| hash_path_input(context, path, stat_cache.as_deref()))
            .collect::<Vec<eyre::Result<_>>>();
        hashed.into_iter().collect::<eyre::Result<Vec<_>>>()?
    };
    if let Some(cache) = &stat_cache {
        cache.flush();
    }
    for path_input in path_inputs {
        input.extend_from_slice(&path_input);
    }
    Ok(ContentHash::from_bytes(&input, ContentHashAlgorithm::Blake3).to_string())
}

fn hash_path_input(
    context: &ExecutionContext<'_>,
    path: &Path,
    stat_cache: Option<&DevStatHashCache>,
) -> eyre::Result<Vec<u8>> {
    context.bail_if_cancelled()?;
    #[cfg(feature = "tracy")]
    let _span = debug_span!(target: ENGINE_TRACE_TARGET, "hash_path_input").entered();
    context.assert_allowed_input(path)?;
    let normalized = if context.verify_compilation_outputs
        && context
            .held_neoform_compile_jar
            .is_some_and(|held| project_compile_identity::is_bound(path, held))
    {
        "sfm:bound_neoform_classes@1".to_owned()
    } else {
        path.to_string_lossy().replace('\\', "/")
    };
    let mut input = Vec::new();
    input.extend_from_slice(b"path:");
    input.extend_from_slice(normalized.as_bytes());
    input.extend_from_slice(b"\n");

    if path.is_file() {
        context.bail_if_cancelled()?;
        #[cfg(feature = "tracy")]
        let _span = debug_span!(target: ENGINE_TRACE_TARGET, "hash_path_input_file").entered();
        input.extend_from_slice(b"file:");
        input.extend_from_slice(hash_input_file(path, stat_cache)?.to_string().as_bytes());
        input.extend_from_slice(b"\n");
        return Ok(input);
    }

    if path.is_dir() {
        let files = {
            let _span =
                debug_span!(target: ENGINE_TRACE_TARGET, "hash_path_input_dir_collect").entered();
            collect_files_under_cancellable(context, path)?
        };
        input.extend_from_slice(b"dir\n");
        let entry_inputs = {
            let _span =
                debug_span!(target: ENGINE_TRACE_TARGET, "hash_path_input_dir_entries", files = files.len()).entered();
            files
                .par_iter()
                .map(|file| hash_directory_entry_input(context, path, file, stat_cache))
                .collect::<Vec<eyre::Result<_>>>()
                .into_iter()
                .collect::<eyre::Result<Vec<_>>>()?
        };
        for entry_input in entry_inputs {
            input.extend_from_slice(&entry_input);
        }
        return Ok(input);
    }

    input.extend_from_slice(b"missing\n");
    Ok(input)
}

fn hash_directory_entry_input(
    context: &ExecutionContext<'_>,
    root: &Path,
    file: &Path,
    stat_cache: Option<&DevStatHashCache>,
) -> eyre::Result<Vec<u8>> {
    context.bail_if_cancelled()?;
    #[cfg(feature = "tracy")]
    let _span = debug_span!(target: ENGINE_TRACE_TARGET, "hash_directory_entry_input").entered();
    context.assert_allowed_input(file)?;
    let relative = relative_zip_name(root, file)?;
    let hash = hash_input_file(file, stat_cache)?;
    let mut input = Vec::new();
    input.extend_from_slice(b"entry:");
    input.extend_from_slice(relative.as_bytes());
    input.extend_from_slice(b":");
    input.extend_from_slice(hash.to_string().as_bytes());
    input.extend_from_slice(b"\n");
    Ok(input)
}

fn hash_input_file(
    path: &Path,
    stat_cache: Option<&DevStatHashCache>,
) -> eyre::Result<ContentHash> {
    if let Some(cache) = stat_cache {
        cache.hash_file(path, ContentHashAlgorithm::Blake3)
    } else {
        ContentHash::from_path(path, ContentHashAlgorithm::Blake3)
    }
}
