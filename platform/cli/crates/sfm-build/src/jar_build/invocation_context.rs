use super::JavaTrustConfig;
use super::MinecraftToolchainEnvironment;
use crate::paths::AppHome;
use crate::paths::CacheHome;

/// Host and application configuration selected for a single invocation.
#[derive(Clone, Debug)]
pub struct InvocationContext {
    pub app_home: AppHome,
    pub host: MinecraftToolchainEnvironment,
    pub java_trust: JavaTrustConfig,
    /// Application cache fallback. An explicitly selected native root takes precedence.
    pub cache_home: Option<CacheHome>,
}
