use super::DependencySourceSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
pub struct DependencySourceSelectionArgs {
    /// Historical branch selector. Choose exactly one of --branch, --project-root, or --projection.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,
    /// Exact generated project root registered in its checkout's catalog.
    #[facet(default, args::named)]
    pub project_root: Option<PathBuf>,
    /// Projection key in the source catalog.
    #[facet(default, args::named)]
    pub projection: Option<String>,
    /// Checkout containing the source catalog. Requires --projection.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
}

impl DependencySourceSelectionArgs {
    pub(super) fn selection(&self) -> eyre::Result<DependencySourceSelection> {
        eyre::ensure!(
            self.repo_root.is_none() || self.projection.is_some(),
            "--repo-root requires --projection"
        );
        match (&self.branch, &self.project_root, &self.projection) {
            (Some(branch), None, None) => Ok(DependencySourceSelection::Branch(branch.clone())),
            (None, Some(root), None) => Ok(DependencySourceSelection::ProjectRoot(root.clone())),
            (None, None, Some(key)) => Ok(DependencySourceSelection::Projection {
                key: key.clone(),
                repo_root: self.repo_root.clone(),
            }),
            _ => Err(eyre::eyre!(
                "Select exactly one of --projection, --project-root, or --branch"
            )),
        }
    }
}
