use super::ReviewSessionCreateArgs;
use super::ReviewSessionFreshnessOutput;
use super::ReviewSessionQueryArgs;
use super::ReviewSessionRefreshArgs;
use super::ReviewSessionResolveArgs;
use super::ReviewSessionResolveOutput;
use super::ReviewSessionStatusArgs;
use super::repository_relationships::inspect_repository_relationships;
use super::resolve_review_ledger::resolve_ledger_at;
use super::review_paths::resolve_path;
use super::review_paths::resolve_review_document_path;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_release_review::release_review_source_probe::read_bindings;
use sfm_release_review::review_session_v1::sha256;
use std::fs::read_to_string;
use std::path::Path;

#[derive(Facet, Debug)]
pub struct ReviewSessionArgs {
    #[facet(args::subcommand)]
    pub command: ReviewSessionCommand,
}

impl ReviewSessionArgs {
    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        match self.command {
            ReviewSessionCommand::Create(args) => args.invoke_in(invocation_dir),
            ReviewSessionCommand::CreateLedger(args) => args.invoke_ledger_in(invocation_dir),
            ReviewSessionCommand::Refresh(args) => args.invoke_in(invocation_dir),
            ReviewSessionCommand::Query(args) => args.invoke_in(invocation_dir),
            ReviewSessionCommand::Status(args) => args.invoke_in(invocation_dir),
            ReviewSessionCommand::Freshness(args) => args.invoke_freshness_in(invocation_dir),
            ReviewSessionCommand::FreshnessOf(args) => {
                let path = resolve_review_document_path(invocation_dir, &args.file);
                let request = args.request_file.ok_or_else(|| {
                    eyre::eyre!(
                        "freshness-of requires --request-file with observed source bindings"
                    )
                })?;
                let bindings = read_bindings(&resolve_path(invocation_dir, &request))?;
                Ok(CliOutput::facet(ReviewSessionFreshnessOutput {
                    schema: "sfm.release-review-freshness/1".into(),
                    repository_relationships: inspect_repository_relationships(
                        invocation_dir,
                        &path,
                        &bindings,
                    )?,
                }))
            }
            ReviewSessionCommand::Resolve(args) => {
                let path = resolve_review_document_path(invocation_dir, &args.file);
                let input_path = args
                    .request_file
                    .as_ref()
                    .map_or_else(|| path.clone(), |p| resolve_path(invocation_dir, p));
                let input = read_to_string(input_path)?;
                let resolution = resolve_ledger_at(&path, &input)?;
                Ok(CliOutput::facet(ReviewSessionResolveOutput {
                    schema: "sfm.release-review-resolve/3".into(),
                    authority_sha256: sha256(input.as_bytes()),
                    resolution,
                }))
            }
        }
    }
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum ReviewSessionCommand {
    /// Create one canonical, commit-friendly review document from a pinned Git range.
    Create(ReviewSessionCreateArgs),
    /// Create a small target-only review; working-tree bytes are retained only when commented on.
    CreateLedger(ReviewSessionCreateArgs),
    /// Refresh producer-owned state while preserving human review progress.
    Refresh(ReviewSessionRefreshArgs),
    /// Evaluate a set expression against the pinned review domain.
    Query(ReviewSessionQueryArgs),
    /// Report fail-closed completion and semantic-state identity.
    Status(ReviewSessionStatusArgs),
    /// Read-only pinned-versus-current Git and working-tree evidence, without the completion corpus.
    Freshness(ReviewSessionStatusArgs),
    /// Compare exact already-observed source bindings with current source, without resolving a new ledger observation.
    FreshnessOf(ReviewSessionResolveArgs),
    /// Resolve a sparse ledger into a transient observation without modifying the review file.
    Resolve(ReviewSessionResolveArgs),
}
