use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::paths::CacheHome;
use std::path::Path;

pub(super) struct NativeSdkEnvironment<'a> {
    pub(super) host: &'a MinecraftToolchainEnvironment,
    pub(super) cache_home: Option<&'a CacheHome>,
    pub(super) invocation_dir: &'a Path,
}
