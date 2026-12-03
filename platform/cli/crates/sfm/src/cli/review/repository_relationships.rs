use super::ReviewSessionRepositoryDiagnosticOutput;
use super::ReviewSessionRepositoryRelationshipOutput;
use super::ReviewSessionWorkingTreeOutput;
use super::review_paths::resolve_bound_repository_root;
use super::review_session_repository_relationship_output::repository_relationship_output;
use super::review_session_working_tree_output::working_tree_output;
use sfm_core::cancellation::CancellationToken;
use sfm_release_review::release_review_capture::WorkingTreeCaptureV1;
use sfm_release_review::release_review_git;
use sfm_release_review::release_review_v1;
use sfm_release_review::release_review_working_tree::WorkingTreeReviewConfig;
use sfm_release_review::release_review_working_tree::scope_matches;
use std::path::Path;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub(super) fn inspect_repository_relationships(
    invocation_dir: &Path,
    review_path: &Path,
    bindings: &[release_review_v1::RepositoryBindingV1],
) -> eyre::Result<Vec<ReviewSessionRepositoryRelationshipOutput>> {
    let mut repository_relationships = bindings
        .iter()
        .map(|binding| {
            let repository_root =
                resolve_bound_repository_root(invocation_dir, review_path, binding);
            if let Some(saved) = &binding.working_tree_capture {
                return Ok(inspect_capture_relationship(
                    binding,
                    saved,
                    &repository_root,
                ));
            }
            let relationship = release_review_git::classify_ambient_repository_relationship(
                &repository_root,
                binding
                    .candidate_commit
                    .as_deref()
                    .ok_or_else(|| eyre::eyre!("Git review binding has no candidate commit"))?,
                &binding.review_evidence_paths,
            );
            let working_tree = release_review_git::inspect_working_tree(
                &repository_root,
                &binding.review_evidence_paths,
            );
            let mut output = repository_relationship_output(binding, relationship);
            let mut tree = working_tree_output(working_tree);
            if output.ambient_head != tree.head {
                tree.source_dirty = None;
                tree.diagnostics
                    .push(ReviewSessionRepositoryDiagnosticOutput {
                        code: "working-tree.head-changed-during-status".to_owned(),
                        message:
                            "HEAD changed between ancestry and working-tree checks; retry status"
                                .to_owned(),
                    });
            }
            output.working_tree = Some(tree);
            Ok(output)
        })
        .collect::<eyre::Result<Vec<_>>>()?;
    repository_relationships.sort_by(|left, right| {
        left.lane_id
            .cmp(&right.lane_id)
            .then_with(|| left.repository_id.cmp(&right.repository_id))
            .then_with(|| left.repository_root.cmp(&right.repository_root))
    });
    Ok(repository_relationships)
}

fn inspect_capture_relationship(
    binding: &release_review_v1::RepositoryBindingV1,
    saved: &WorkingTreeCaptureV1,
    root: &Path,
) -> ReviewSessionRepositoryRelationshipOutput {
    let relationship = release_review_git::classify_ambient_repository_relationship(
        root,
        &saved.observed_head_commit,
        &binding.review_evidence_paths,
    );
    let mut output = repository_relationship_output(binding, relationship);
    output.candidate_commit = None;
    output.candidate_id = Some(saved.id.clone());
    for diagnostic in &mut output.diagnostics {
        if diagnostic.code == "ambient.head-exact" {
            diagnostic.message = "ambient HEAD equals the commit observed when disk was captured; this does not establish captured-content freshness".into();
        }
    }
    let mut tree = ReviewSessionWorkingTreeOutput {
        schema: "sfm.release-review.working-tree-evidence/1".into(),
        checked_at_unix_millis: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |value| {
                u64::try_from(value.as_millis()).unwrap_or(u64::MAX)
            }),
        head: output.ambient_head.clone(),
        source_dirty: None,
        changes: vec![],
        diagnostics: vec![],
    };
    let result = (|| {
        let evidence = binding
            .review_evidence_paths
            .first()
            .ok_or_else(|| eyre::eyre!("capture binding has no original output exclusion"))?;
        let config = WorkingTreeReviewConfig {
            repository_root: root.to_owned(),
            lane_id: binding.lane_id.clone(),
            repository_id: binding.repository_id.clone(),
            before: binding.before_commit.clone(),
            scope_paths: saved.scope_paths.clone(),
            excluded_paths: saved.excluded_paths.clone(),
            include_untracked: saved.include_untracked,
            review_evidence_path: evidence.clone(),
        };
        scope_matches(&config, saved, &CancellationToken::new())
    })();
    match result {
        Ok((matches, head)) if Some(&head) == output.ambient_head.as_ref() => {
            output.capture_scope_matches = Some(matches);
            tree.source_dirty = Some(!matches);
            tree.diagnostics.push(ReviewSessionRepositoryDiagnosticOutput {
                code: if matches { "capture.scope-exact" } else { "capture.scope-changed" }.into(),
                message: if matches {
                    "Current scoped disk content matches the saved capture. The changes array is not a per-path capture comparison."
                } else {
                    "Current scoped disk content differs from the saved capture. The changes array is not a per-path capture comparison; an empty array does not mean no source changed. Create a new capture to review the newer bytes."
                }.into(),
            });
        }
        Ok(_) => tree
            .diagnostics
            .push(ReviewSessionRepositoryDiagnosticOutput {
                code: "capture.head-changed-during-status".into(),
                message: "HEAD changed during the capture freshness check; retry".into(),
            }),
        Err(error) => tree
            .diagnostics
            .push(ReviewSessionRepositoryDiagnosticOutput {
                code: "capture.scope-unavailable".into(),
                message: error.to_string(),
            }),
    }
    output.working_tree = Some(tree);
    output
}
