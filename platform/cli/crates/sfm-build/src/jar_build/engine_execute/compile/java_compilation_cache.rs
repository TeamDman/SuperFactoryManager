use super::super::graph::cache_state_matches_outputs;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::engine_run::ExecutionContext;
#[cfg(target_os = "linux")]
use crate::jar_build::engine::linux_forge_cache;
use crate::jar_build::engine::project_compilation_cache;
#[cfg(any(windows, target_os = "linux"))]
use crate::jar_build::local_dependency_cache::environment_allows_reuse;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn project_java_cache_reuse_allowed(
    context: &ExecutionContext<'_>,
) -> eyre::Result<bool> {
    context.bail_if_cancelled()?;
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan)
        && (!context
            .linux_forge
            .lock()
            .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
            .ready_for_compiler()
            || context
                .selected_dependency_remaps
                .lock()
                .map_err(|_poisoned| eyre::eyre!("selected remaps poisoned"))?
                .is_none())
    {
        return Ok(false);
    }
    #[cfg(any(windows, target_os = "linux"))]
    {
        Ok(context.compiler_image_identity.is_some()
            && environment_allows_reuse(&context.plan.host))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = context;
        Ok(false)
    }
}

pub(in crate::jar_build::engine) fn write_project_java_cache(
    context: &ExecutionContext<'_>,
    state: &Path,
    fingerprint: &str,
    outputs: &[(&str, &Path)],
) -> eyre::Result<()> {
    context.recheck_compiler_image()?;
    if project_java_cache_reuse_allowed(context)? {
        project_compilation_cache::record_admitted(
            &context.plan.cache_dir,
            state,
            fingerprint,
            outputs,
            &[],
            || context.bail_if_cancelled(),
            || context.recheck_compiler_image(),
        )
    } else {
        // Do not leave an older valid marker authorizing outputs overwritten
        // by a compiler whose execution image/environment was unbound.
        project_compilation_cache::invalidate(&context.plan.cache_dir, state, || {
            context.bail_if_cancelled()
        })
    }
}

pub(in crate::jar_build::engine) fn verified_java_cache_matches(
    context: &ExecutionContext<'_>,
    state: &Path,
    fingerprint: &str,
    outputs: &[(&str, &Path)],
) -> eyre::Result<bool> {
    context.bail_if_cancelled()?;
    context.plan.recheck_named_sdk()?;
    context.recheck_compiler_image()?;
    let matches = !context.plan.refresh
        && project_java_cache_reuse_allowed(context)?
        && project_compilation_cache::matches(
            &context.plan.cache_dir,
            state,
            fingerprint,
            outputs,
            || context.bail_if_cancelled(),
        )?;
    context.recheck_compiler_image()?;
    Ok(matches)
}

pub(in crate::jar_build::engine) fn required_main_class_output(classes_dir: &Path) -> PathBuf {
    classes_dir
        .join("ca")
        .join("teamdman")
        .join("sfm")
        .join("SFM.class")
}

pub(super) fn main_explicit_output_files<'a>(
    context: &ExecutionContext<'_>,
    ap_mapping: &'a Path,
) -> Vec<(&'static str, &'a Path)> {
    #[cfg(target_os = "linux")]
    if linux_forge_cache::eligible(context.plan) {
        return vec![("mixin_ap_mapping", ap_mapping)];
    }
    let _ = (context, ap_mapping);
    Vec::new()
}

pub(in crate::jar_build::engine) fn main_compilation_cache_matches(
    context: &ExecutionContext<'_>,
    state_path: &Path,
    expected_state: &str,
    classes_dir: &Path,
    main_refmap: &Path,
) -> eyre::Result<bool> {
    let required_main_class = required_main_class_output(classes_dir);
    if context.verify_compilation_outputs {
        context.bail_if_cancelled()?;
        context.plan.recheck_named_sdk()?;
        context.recheck_compiler_image()?;
        let matches = !context.plan.refresh
            && project_java_cache_reuse_allowed(context)?
            && required_main_class.is_file()
            && (context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
                || main_refmap.is_file())
            && project_compilation_cache::matches_with_files(
                &context.plan.cache_dir,
                state_path,
                expected_state,
                &[
                    ("classes", classes_dir),
                    (
                        "resources",
                        main_refmap.parent().ok_or_else(|| {
                            eyre::eyre!("Main compilation refmap has no parent directory")
                        })?,
                    ),
                ],
                &main_explicit_output_files(
                    context,
                    &context
                        .plan
                        .cache_dir
                        .join("project/compileJava-mappings.tsrg"),
                ),
                || context.bail_if_cancelled(),
            )?;
        context.recheck_compiler_image()?;
        return Ok(matches);
    }
    Ok(!context.immutable_neoform_profile
        && cache_state_matches_outputs(
            context,
            state_path,
            expected_state,
            &[classes_dir],
            &[&required_main_class],
        )?
        && (context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
            || main_refmap.is_file()))
}
