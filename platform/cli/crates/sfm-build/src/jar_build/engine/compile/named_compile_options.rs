use super::named_pinned_sdk::NamedPinnedSdk;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::paths::CacheHome;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug)]
pub struct NamedCompileOptions {
    pub host: MinecraftToolchainEnvironment,
    pub java_trust: JavaTrustConfig,
    pub cache_home: Option<CacheHome>,
    pub java_home: PathBuf,
    pub cache_root: Option<PathBuf>,
    pub pinned_sdk: Option<Arc<NamedPinnedSdk>>,
    pub isolated_project_cache: Option<String>,
    pub rebuild_shared_mcp: bool,
    pub explain_rebuild: bool,
    pub wait_for_build_lock: bool,
}
