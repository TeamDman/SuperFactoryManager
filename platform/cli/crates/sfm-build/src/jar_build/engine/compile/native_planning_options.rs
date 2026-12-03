use super::named_pinned_sdk::NamedPinnedSdk;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildOptions;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::native_cache_root;
use crate::paths::CacheHome;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each independent planning flag is copied directly from the caller's build options."
)]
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
    pub(in crate::jar_build::engine) allow_local_artifact_cache: bool,
    pub(in crate::jar_build::engine) artifact_sources: Vec<PathBuf>,
    pub(in crate::jar_build::engine) require_portable_artifacts: bool,
}

impl From<&BuildOptions> for NativePlanningOptions {
    fn from(value: &BuildOptions) -> Self {
        Self {
            cache_home: value.cache_home.clone(),
            host: value.host.clone(),
            java_trust: value.java_trust.clone(),
            derived_cache_root: None,
            pinned_sdk: None,
            isolated_project_cache: None,
            output_name: value.output_name.clone(),
            reuse_named_candidate: false,
            mode: value.mode,
            java_home: value.java_home.clone(),
            refresh: value.refresh,
            allow_local_artifact_cache: value.allow_local_artifact_cache,
            artifact_sources: value.artifact_sources.clone(),
            require_portable_artifacts: value.require_portable_artifacts,
        }
    }
}
