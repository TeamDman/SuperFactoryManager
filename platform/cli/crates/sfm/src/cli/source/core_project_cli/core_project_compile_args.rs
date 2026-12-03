use super::CoreProjectSelectionArgs;
use facet::Facet;
use figue::{self as args};
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreProjectCompileArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Declared schema-4 dependency profile (defaults to rust-toolchain).
    #[facet(default, args::named)]
    pub dependency_profile: Option<String>,
    /// Explicit SDK home; otherwise use the selected lock pin or legacy exact-major JDK.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Guarded native root override; defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    /// Compile in an isolated build directory under the selected projection.
    /// Stable names can be reused for an unchanged reconstruction check.
    #[facet(default, args::named)]
    pub isolated_project_cache: Option<String>,
    /// Rebuild the checked shared MCP producer without refreshing locked dependencies.
    /// Requires an isolated dev 1.19.2 compile.
    #[facet(default = false, args::named)]
    pub rebuild_shared_mcp: bool,
    /// Create-only alternate JAR basename; preserves an existing canonical output.
    #[facet(default, args::named)]
    pub output_name: Option<String>,
    #[facet(default = false, args::named)]
    pub explain_rebuild: bool,
    #[facet(default = false, args::named)]
    pub wait_for_build_lock: bool,
}
