use facet::Facet;
use figue::{self as args};
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct ReviewSessionResolveArgs {
    /// Authoritative review path, used for repository context and self-exclusion.
    #[facet(args::named)]
    pub file: PathBuf,
    /// Optional exact ledger bytes captured by a caller; does not change path context.
    #[facet(default, args::named)]
    pub request_file: Option<PathBuf>,
}
