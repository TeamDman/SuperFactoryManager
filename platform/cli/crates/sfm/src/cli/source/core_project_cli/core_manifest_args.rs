use facet::Facet;
use figue::{self as args};
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreManifestArgs {
    /// Repository root containing projections.json; defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Repeat for paths relative to the core template. Omit or use * for all files.
    #[facet(default, args::named)]
    pub file: Vec<String>,
    /// Repeat for exact projection keys; omitted or * means all projections.
    #[facet(default, args::named)]
    pub projection: Vec<String>,
    /// Allow dirty selected outputs, optionally restricted to a repository-relative path.
    #[facet(default, args::named)]
    #[expect(
        clippy::option_option,
        reason = "Figue distinguishes absent, bare and path-scoped --allow-dirty"
    )]
    pub allow_dirty: Option<Option<String>>,
    #[facet(default = false, args::named)]
    pub dry_run: bool,
}
