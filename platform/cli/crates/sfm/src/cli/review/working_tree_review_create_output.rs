use facet::Facet;
use sfm_release_review::release_review_v1::CompletionStatusV1;

#[derive(Debug, Facet)]
pub struct WorkingTreeReviewCreateOutput {
    pub schema: String,
    pub file: String,
    pub lane_id: String,
    pub before_label: String,
    pub before_commit: String,
    pub candidate_source_kind: String,
    pub candidate_id: String,
    pub observed_head_commit: String,
    pub captured_at_unix_ms: u64,
    pub scope_paths: Vec<String>,
    pub excluded_paths: Vec<String>,
    pub include_untracked: bool,
    pub raw_change_count: usize,
    pub review_unit_count: usize,
    pub represented_corpus_side_path_count: usize,
    pub explicitly_unsupported_corpus_side_path_count: usize,
    pub reconciliation_complete: bool,
    pub completion_status: CompletionStatusV1,
}
