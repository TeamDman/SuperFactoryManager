use super::review_paths::resolve_path;
use crate::cli::output::CliOutput;
use eyre::Context as _;
use facet::Facet;
use figue::{self as args};
use sfm_release_review::release_review_java_diff::produce_java_structured_diff;
use sfm_release_review::release_review_surface_v1::ReviewSurfaceKindV1;
use sfm_release_review::release_review_surface_v1::ReviewSurfaceLimitsV1;
use sfm_release_review::release_review_surface_v1::parse_request;
use sfm_release_review::release_review_text_diff::produce_text_diff;
use std::fs::read_to_string;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct ReviewSurfaceGenerateArgs {
    /// Versioned `sfm.review-surface-request/1` JSON input.
    #[facet(args::named)]
    pub request_file: PathBuf,
}

impl ReviewSurfaceGenerateArgs {
    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        let request_path = resolve_path(invocation_dir, &self.request_file);
        let request_text = read_to_string(&request_path).wrap_err_with(|| {
            format!(
                "could not read review-surface request {}",
                request_path.display()
            )
        })?;
        let request = parse_request(&request_text)?;
        let limits = ReviewSurfaceLimitsV1::default();
        request.validate(limits)?;
        let surface = match request.surface_kind {
            ReviewSurfaceKindV1::TextPatch | ReviewSurfaceKindV1::TextDiff => {
                produce_text_diff(&request, limits)?
            }
            ReviewSurfaceKindV1::JavaStructuredDiff => {
                produce_java_structured_diff(&request, limits)?
            }
        };
        surface.validate_against(&request, limits)?;
        Ok(CliOutput::facet(surface))
    }
}
