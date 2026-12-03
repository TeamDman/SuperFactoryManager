use super::CoreProjectCompileArgs;
use super::native_sdk_environment::NativeSdkEnvironment;
use crate::cli::InvocationHomes;
use eyre::Result;
use eyre::WrapErr;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::NamedCompileOptions;
use sfm_build::jar_build::engine::NamedPinnedSdk;
use sfm_build::jar_build::engine::SdkAvailability;
use sfm_build::jar_build::engine::preflight_named_cache_root;
use sfm_build::jar_build::engine::resolve_native_cache_path;
use sfm_build::jar_build::engine::select_named_pinned_sdk;
use sfm_build::jdk::resolve_exact_java;
use sfm_build::jdk::resolve_exact_java_for_minecraft_dir;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_projection::checked_path::checked_directory;
use sfm_projection::checked_path::checked_file;
use sfm_projection::core_catalog::CoreCatalog;
use sfm_projection::native_project_target::native_tool_java_major;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) struct NativeSdkSelection {
    host: MinecraftToolchainEnvironment,
    pub(super) home: PathBuf,
    pub(super) cache_root: PathBuf,
    pub(super) pinned: Option<Arc<NamedPinnedSdk>>,
    required_major: u32,
}

impl NativeSdkSelection {
    pub(super) fn compile_options(
        self,
        homes: &InvocationHomes,
        args: &CoreProjectCompileArgs,
    ) -> NamedCompileOptions {
        NamedCompileOptions {
            cache_home: homes.available_cache_home().cloned(),
            host: self.host,
            java_trust: homes.java_trust().clone(),
            java_home: self.home,
            cache_root: Some(self.cache_root),
            pinned_sdk: self.pinned,
            isolated_project_cache: args.isolated_project_cache.clone(),
            rebuild_shared_mcp: args.rebuild_shared_mcp,
            explain_rebuild: args.explain_rebuild,
            wait_for_build_lock: args.wait_for_build_lock,
        }
    }

    pub(super) fn recheck(
        &self,
        args: &CoreProjectCompileArgs,
        selected: &CoreCatalog,
        cache_home: Option<&CacheHome>,
        invocation_dir: &Path,
        cancellation: &CancellationToken,
    ) -> Result<bool> {
        let current_root =
            resolve_native_cache_path(&selected.repo_root, args.cache_root.as_deref(), cache_home);
        if current_root != self.cache_root {
            return Ok(false);
        }
        if let Some(pinned) = &self.pinned {
            let project = selected
                .repo_root
                .join(selected.catalog.project_dir(&args.project.projection)?);
            pinned.recheck_lock(
                &project.join("sfm-toolchain.lock.json"),
                self.required_major,
                cancellation,
            )?;
            return Ok(pinned.home() == self.home);
        }
        Ok(resolve_native_sdk_home(
            &self.host,
            args,
            selected,
            self.required_major,
            SdkAvailability::InstallIfMissing,
            cache_home,
            invocation_dir,
        )? == self.home)
    }
}

pub(super) fn select_native_sdk(
    NativeSdkEnvironment {
        host,
        cache_home,
        invocation_dir,
    }: NativeSdkEnvironment<'_>,
    args: &CoreProjectCompileArgs,
    selected: &CoreCatalog,
    compiler_major: u16,
    availability: SdkAvailability<'_>,
    cancellation: &CancellationToken,
) -> Result<NativeSdkSelection> {
    let entry = selected.catalog.entry(&args.project.projection)?;
    let required_major =
        native_tool_java_major(entry.target_id()?, &entry.minecraft_version, compiler_major)?;
    let project = selected
        .repo_root
        .join(selected.catalog.project_dir(&args.project.projection)?);
    let root =
        resolve_native_cache_path(&selected.repo_root, args.cache_root.as_deref(), cache_home);
    if args.java_home.is_none()
        && let Some(pinned) = select_named_pinned_sdk(
            host,
            &root,
            &selected.repo_root,
            &project,
            required_major,
            availability,
            cancellation,
        )?
    {
        return Ok(NativeSdkSelection {
            host: host.clone(),
            home: pinned.home().to_path_buf(),
            cache_root: pinned.cache_root().to_path_buf(),
            pinned: Some(pinned),
            required_major,
        });
    }
    let home = resolve_native_sdk_home(
        host,
        args,
        selected,
        required_major,
        availability,
        cache_home,
        invocation_dir,
    )?;
    let cache_root = preflight_named_cache_root(&root, &selected.repo_root, &project, &home)?;
    Ok(NativeSdkSelection {
        host: host.clone(),
        home,
        cache_root,
        pinned: None,
        required_major,
    })
}

pub(super) fn resolve_native_sdk_home(
    host: &MinecraftToolchainEnvironment,
    args: &CoreProjectCompileArgs,
    selected: &CoreCatalog,
    tool_major: u32,
    availability: SdkAvailability<'_>,
    cache_home: Option<&CacheHome>,
    invocation_dir: &Path,
) -> Result<PathBuf> {
    if let Some(explicit) = args.java_home.as_deref() {
        return preflight_native_sdk_home(explicit, invocation_dir);
    }
    let project_root = selected
        .repo_root
        .join(selected.catalog.project_dir(&args.project.projection)?);
    let cache_home = CacheHome(resolve_native_cache_path(
        &selected.repo_root,
        args.cache_root.as_deref(),
        cache_home,
    ));
    let resolved = match availability {
        SdkAvailability::InstallIfMissing => {
            resolve_exact_java_for_minecraft_dir(host, &project_root, tool_major, None, &cache_home)
        }
        SdkAvailability::ExistingOnly(_) => resolve_exact_java(host, tool_major),
    }
    .wrap_err("cannot select the projection's JDK; synchronize its lock or pass --java-home")?;
    let home = resolved.home.as_deref().ok_or_else(|| {
        eyre::eyre!(
            "selected Java {} has no JDK home; install a verified JDK or pass --java-home",
            resolved.executable.display()
        )
    })?;
    preflight_native_sdk_home(home, invocation_dir)
}

pub(super) fn preflight_native_sdk_home(path: &Path, invocation_dir: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        invocation_dir.join(path)
    };
    let home = checked_directory(&absolute)?;
    for relative in [
        if cfg!(windows) {
            "bin/java.exe"
        } else {
            "bin/java"
        },
        if cfg!(windows) {
            "bin/javac.exe"
        } else {
            "bin/javac"
        },
        "release",
        "lib/modules",
    ] {
        checked_file(&home, relative)?;
    }
    Ok(home)
}
