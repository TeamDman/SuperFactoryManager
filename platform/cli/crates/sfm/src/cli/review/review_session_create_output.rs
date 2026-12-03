use facet::Facet;
use sfm_release_review::release_review_v1::CompletionStatusV1;

#[derive(Facet, Debug)]
pub struct ReviewSessionCreateOutput {
    pub schema: String,
    pub file: String,
    pub lane_id: String,
    pub before_label: String,
    pub before_commit: String,
    pub before_tree: String,
    pub candidate_label: String,
    pub candidate_commit: String,
    pub candidate_tree: String,
    pub raw_change_count: usize,
    pub raw_side_path_count: usize,
    pub review_unit_count: usize,
    pub represented_corpus_side_path_count: usize,
    pub explicitly_unsupported_corpus_side_path_count: usize,
    pub reconciliation_complete: bool,
    pub completion_status: CompletionStatusV1,
}
