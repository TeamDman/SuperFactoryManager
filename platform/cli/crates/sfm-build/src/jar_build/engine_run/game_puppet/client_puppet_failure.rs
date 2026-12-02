use super::super::game_test::game_test_results::take_leading_usize;
use super::super::game_test::game_test_results::take_usize_before;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::jar_build::engine) struct ClientPuppetFailure {
    pub(in crate::jar_build::engine) required_failed: usize,
    pub(in crate::jar_build::engine) optional_failed: usize,
    pub(in crate::jar_build::engine) required_count: usize,
    pub(in crate::jar_build::engine) total_count: usize,
}

pub(in crate::jar_build::engine) fn extract_client_puppet_failure(
    output: &str,
) -> Option<ClientPuppetFailure> {
    let prefix = "SFM_CLIENT_PUPPET_TESTS_FAILED required_failed=";
    for (start, _) in output.match_indices(prefix) {
        let after_prefix = &output[start + prefix.len()..];
        let Some((required_failed, after_required_failed)) =
            take_usize_before(after_prefix, " optional_failed=")
        else {
            continue;
        };
        let Some((optional_failed, after_optional_failed)) =
            take_usize_before(after_required_failed, " required=")
        else {
            continue;
        };
        let Some((required_count, after_required_count)) =
            take_usize_before(after_optional_failed, " total=")
        else {
            continue;
        };
        let total_count = take_leading_usize(after_required_count)?;
        return Some(ClientPuppetFailure {
            required_failed,
            optional_failed,
            required_count,
            total_count,
        });
    }
    None
}
