use eyre::Result;
use eyre::eyre;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::BuildSelection;
use sfm_core::paths::AppHome;
use sfm_projection::sfm_repo_path::SfmRepoPath;
use std::path::Path;
use std::path::PathBuf;

/// Validated selector choosing either catalog projections or legacy Git worktree branches.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum WorkspaceTargetSelection {
    Branch(BranchSelector),
    Projection {
        selector: String,
        repo_root: Option<PathBuf>,
    },
}

impl WorkspaceTargetSelection {
    pub(crate) fn from_cli(
        branch: Option<BranchSelector>,
        projection: Option<String>,
        repo_root: Option<PathBuf>,
    ) -> Result<Self> {
        match (branch, projection) {
            (Some(_), Some(_)) => Err(eyre!("Pass either --projection or --branch, not both.")),
            (None, None) => Err(eyre!(
                "Specify either --projection <key-or-glob> or --branch <selector>."
            )),
            (Some(_), None) if repo_root.is_some() => Err(eyre!(
                "--repo-root requires --projection and cannot be combined with --branch."
            )),
            (Some(branch), None) => Ok(Self::Branch(branch)),
            (None, Some(selector)) => Ok(Self::Projection {
                selector,
                repo_root,
            }),
        }
    }

    pub(crate) fn into_build_selection(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> Result<BuildSelection> {
        match self {
            Self::Branch(branch) => Ok(BuildSelection::Worktree(branch.into_query(app_home)?)),
            Self::Projection {
                selector,
                repo_root,
            } => {
                let repo_root = SfmRepoPath::discover_for_app_home(
                    repo_root.as_deref(),
                    invocation_dir,
                    app_home,
                )?;
                let projections = repo_root
                    .read_projections()?
                    .matching_glob_projections(&selector)?;
                Ok(BuildSelection::Projection {
                    repo_root,
                    projections,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WorkspaceTargetSelection;
    use sfm_build::branch_selector::BranchSelector;
    use std::path::PathBuf;

    #[test]
    fn validates_exclusive_projection_and_branch_selectors() {
        assert_eq!(
            WorkspaceTargetSelection::from_cli(None, Some("sfm-4.35.0/*".to_owned()), None)
                .unwrap(),
            WorkspaceTargetSelection::Projection {
                selector: "sfm-4.35.0/*".to_owned(),
                repo_root: None,
            }
        );
        assert_eq!(
            WorkspaceTargetSelection::from_cli(
                Some(BranchSelector("popular".to_owned())),
                None,
                None
            )
            .unwrap(),
            WorkspaceTargetSelection::Branch(BranchSelector("popular".to_owned()))
        );
        assert!(
            WorkspaceTargetSelection::from_cli(None, None, None)
                .unwrap_err()
                .to_string()
                .contains("--projection")
        );
        assert!(
            WorkspaceTargetSelection::from_cli(
                Some(BranchSelector("popular".to_owned())),
                Some("sfm-4.35.0/*".to_owned()),
                None,
            )
            .unwrap_err()
            .to_string()
            .contains("not both")
        );
        assert!(
            WorkspaceTargetSelection::from_cli(
                Some(BranchSelector("popular".to_owned())),
                None,
                Some(PathBuf::from("repo")),
            )
            .unwrap_err()
            .to_string()
            .contains("--repo-root requires --projection")
        );
    }
}
