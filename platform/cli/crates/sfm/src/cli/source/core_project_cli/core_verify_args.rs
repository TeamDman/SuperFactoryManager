use facet::Facet;
use figue::{self as args};
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreVerifyArgs {
    /// Repository root containing projections.json; defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Maximum simultaneous projections. Defaults to eight.
    #[facet(default, args::named)]
    pub jobs: Option<usize>,
}
