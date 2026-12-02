use super::relative_path::require_relative_path;
use super::validate_contract_values::ensure_unique;
use super::validate_contract_values::require_git_sha1;
use super::validate_contract_values::require_text;
use crate::release_review_capture::WorkingTreeCaptureV1;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct RepositoryBindingV1 {
    pub lane_id: String,
    pub repository_id: String,
    pub root_hint: String,
    pub before_label: String,
    pub before_commit: String,
    pub before_tree: String,
    pub after_label: String,
    #[facet(skip_serializing_if = Option::is_none)]
    pub candidate_commit: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub candidate_tree: Option<String>,
    pub review_evidence_paths: Vec<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub working_tree_capture: Option<WorkingTreeCaptureV1>,
}

impl RepositoryBindingV1 {
    /// Immutable candidate source address, never ambient HEAD.
    #[must_use]
    pub fn candidate_identity(&self) -> Option<&str> {
        self.working_tree_capture
            .as_ref()
            .map(|capture| capture.id.as_str())
            .or(self.candidate_commit.as_deref())
    }

    /// # Errors
    /// A captured working tree is not a Git revision; callers must handle it explicitly.
    pub fn git_candidate(&self) -> Result<&str> {
        if self.working_tree_capture.is_some() {
            return Err(eyre!(
                "operation requires a Git candidate, not a working-tree capture"
            ));
        }
        self.candidate_commit
            .as_deref()
            .ok_or_else(|| eyre!("missing Git candidate"))
    }

    pub(super) fn matches_snapshot_atom(&self, atom: &str) -> bool {
        atom.eq_ignore_ascii_case(&self.before_commit)
            || atom.eq_ignore_ascii_case(&format!("git:{}", self.before_commit))
            || self
                .candidate_identity()
                .is_some_and(|id| atom.eq_ignore_ascii_case(id))
            || self
                .candidate_commit
                .as_ref()
                .is_some_and(|commit| atom.eq_ignore_ascii_case(&format!("git:{commit}")))
    }
}

pub(crate) fn validate_repository_binding(binding: &RepositoryBindingV1) -> Result<()> {
    require_text(&binding.lane_id, "repositoryBinding.laneId")?;
    require_text(&binding.repository_id, "repositoryBinding.repositoryId")?;
    require_text(&binding.root_hint, "repositoryBinding.rootHint")?;
    require_text(&binding.before_label, "repositoryBinding.beforeLabel")?;
    require_git_sha1(&binding.before_commit, "repositoryBinding.beforeCommit")?;
    require_git_sha1(&binding.before_tree, "repositoryBinding.beforeTree")?;
    require_text(&binding.after_label, "repositoryBinding.afterLabel")?;
    match (
        &binding.candidate_commit,
        &binding.candidate_tree,
        &binding.working_tree_capture,
    ) {
        (Some(commit), Some(tree), None) => {
            require_git_sha1(commit, "repositoryBinding.candidateCommit")?;
            require_git_sha1(tree, "repositoryBinding.candidateTree")?;
        }
        (None, None, Some(capture)) => capture.validate()?,
        _ => {
            return Err(eyre!(
                "candidate must be exactly one Git pair or working-tree capture"
            ));
        }
    }
    ensure_unique(
        binding.review_evidence_paths.iter().map(String::as_str),
        "review evidence path",
    )?;
    for path in &binding.review_evidence_paths {
        require_relative_path(path, "review evidence path")?;
    }
    Ok(())
}
