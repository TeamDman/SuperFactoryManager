use super::read_review_document::read_review_document;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_release_review::release_review_v1;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct ReviewSessionQueryArgs {
    /// Portable `sfm.release-review/1` JSON document.
    #[facet(args::named)]
    pub file: PathBuf,
    /// Query expression; unquoted words are joined with one space.
    #[facet(args::positional)]
    pub expression: Vec<String>,
}

impl ReviewSessionQueryArgs {
    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        let expression = self.expression.join(" ");
        if expression.trim().is_empty() {
            return Err(eyre::eyre!(
                "release-review query expression must not be blank"
            ));
        }
        let document = read_review_document(invocation_dir, &self.file)?;
        Ok(CliOutput::facet(release_review_v1::query(
            &document,
            &expression,
        )?))
    }
}
