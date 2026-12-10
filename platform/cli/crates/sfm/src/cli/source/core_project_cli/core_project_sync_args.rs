use super::CoreProjectSelectionArgs;
use facet::Facet;
use figue::{self as args};

#[derive(Debug, Facet)]
pub struct CoreProjectSyncArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Allow dirty selected outputs, optionally restricted to a repository-relative path.
    #[facet(default, args::named)]
    #[expect(
        clippy::option_option,
        reason = "Figue distinguishes absent, bare and path-scoped --allow-dirty"
    )]
    pub allow_dirty: Option<Option<String>>,
}
