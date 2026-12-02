use super::neoform_userdev::neoform_dev_compile_jar;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::engine_run::ExecutionContext;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn loader_dev_compile_jar(
    context: &ExecutionContext<'_>,
) -> eyre::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(path) = context
        .linux_forge
        .lock()
        .map_err(|_poisoned| eyre::eyre!("Linux Forge state poisoned"))?
        .path("forge", "dev_compile.jar")?
    {
        return Ok(path);
    }
    #[cfg(windows)]
    if let Some(held) = context
        .held_forge_dev_jar_path
        .lock()
        .map_err(|_poisoned| eyre::eyre!("Forge dev JAR hold poisoned"))?
        .as_ref()
    {
        return Ok(held.clone());
    }
    if let Some(held) = context.held_neoform_compile_jar {
        return Ok(held.to_path_buf());
    }
    Ok(
        if context.plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            neoform_dev_compile_jar(context)
        } else {
            context
                .plan
                .cache_dir
                .join("forge")
                .join(context.plan.minecraft_version.as_str())
                .join("classes")
                .join("dev-compile.jar")
        },
    )
}
