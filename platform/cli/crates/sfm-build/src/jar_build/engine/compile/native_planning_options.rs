use super::named_pinned_sdk::NamedPinnedSdk;
use crate::jar_build::ArtifactResolutionOptions;
use crate::jar_build::BuildMode;
use crate::jar_build::InvocationContext;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::ProjectBuildOptions;
use crate::jar_build::engine::native_cache_root;
use crate::paths::CacheHome;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(in crate::jar_build::engine) struct NativePlanningOptions {
    pub(in crate::jar_build::engine) host: MinecraftToolchainEnvironment,
    pub(in crate::jar_build::engine) java_trust: JavaTrustConfig,
    pub(in crate::jar_build::engine) cache_home: Option<CacheHome>,
    pub(in crate::jar_build::engine) output_name: Option<String>,
    pub(in crate::jar_build::engine) reuse_named_candidate: bool,
    pub(in crate::jar_build::engine) derived_cache_root:
        Option<Arc<native_cache_root::NativeCacheRoot>>,
    pub(in crate::jar_build::engine) pinned_sdk: Option<Arc<NamedPinnedSdk>>,
    pub(in crate::jar_build::engine) isolated_project_cache: Option<String>,
    pub(in crate::jar_build::engine) mode: BuildMode,
    pub(in crate::jar_build::engine) java_home: Option<PathBuf>,
    pub(in crate::jar_build::engine) refresh: bool,
    pub(in crate::jar_build::engine) artifacts: ArtifactResolutionOptions,
}

impl NativePlanningOptions {
    pub(in crate::jar_build::engine) fn new(
        invocation: &InvocationContext,
        build: &ProjectBuildOptions,
        mode: BuildMode,
    ) -> Self {
        Self {
            cache_home: invocation.cache_home.clone(),
            host: invocation.host.clone(),
            java_trust: invocation.java_trust.clone(),
            derived_cache_root: None,
            pinned_sdk: None,
            isolated_project_cache: None,
            output_name: None,
            reuse_named_candidate: false,
            mode,
            java_home: build.java_home.clone(),
            refresh: build.cache.refresh,
            artifacts: build.artifacts.clone(),
        }
    }
}
