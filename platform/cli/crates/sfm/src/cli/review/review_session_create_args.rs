use super::ReviewLedgerCreateOutput;
use super::ReviewSessionCreateOutput;
use super::WorkingTreeReviewCreateOutput;
use super::review_paths::resolve_output_path;
use super::review_paths::resolve_path;
use super::write_new_atomically::write_new_atomically;
use crate::cli::output::CliOutput;
use eyre::Context as _;
use facet::Facet;
use figue::{self as args};
use gix::objs::Kind;
use sfm_core::cancellation::CancellationToken;
use sfm_release_review::release_review_capture::CaptureBudget;
use sfm_release_review::release_review_git;
use sfm_release_review::release_review_git::open_review_repository;
use sfm_release_review::release_review_ledger::ReviewLedger;
use sfm_release_review::release_review_ledger::TargetLane;
use sfm_release_review::release_review_ledger::to_json;
use sfm_release_review::release_review_materialize;
use sfm_release_review::release_review_v1;
use sfm_release_review::release_review_working_tree::WorkingTreeReviewConfig;
use sfm_release_review::release_review_working_tree::capture;
use sfm_release_review::release_review_working_tree_materialize::materialize;
use sfm_release_review::review_session_v1::sha256;
use std::fs::canonicalize;
use std::path::Path;
use std::path::PathBuf;
use std::process::id as process_id;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

#[derive(Facet, Debug)]
pub struct ReviewSessionCreateArgs {
    /// Canonical `.sfm-review.json` output path. The command refuses to replace an existing file.
    #[facet(args::named)]
    pub file: PathBuf,
    /// Minecraft-version lane identifier used by review queries, for example `1.19.2`.
    #[facet(args::named)]
    pub branch: String,
    /// Prior release tag or commit-ish to resolve and pin.
    #[facet(args::named)]
    pub before: String,
    /// Candidate commit-ish to resolve and pin. Use `HEAD` to pin the current commit.
    #[facet(default, args::named)]
    pub candidate: Option<String>,
    /// Capture current disk bytes, including permitted untracked files, instead of a Git candidate.
    #[facet(default, args::named)]
    pub working_tree: bool,
    /// Explicit repository-relative source scope; repeat for multiple paths. Required for --working-tree.
    #[facet(default, args::named)]
    pub scope: Vec<String>,
    /// Exclude a repository-relative subtree from a working-tree capture; repeat as needed.
    #[facet(default, args::named)]
    pub exclude: Vec<String>,
    /// Exclude all untracked files from a working-tree capture.
    #[facet(default, args::named)]
    pub tracked_only: bool,
    /// Git repository root; defaults to the command invocation directory.
    #[facet(default, args::named)]
    pub repository_root: Option<PathBuf>,
}

impl ReviewSessionCreateArgs {
    fn validate_ledger_source(&self) -> eyre::Result<()> {
        if self.working_tree == self.candidate.is_some() {
            return Err(eyre::eyre!(
                "choose exactly one of --candidate <revision> or --working-tree"
            ));
        }
        if self.working_tree && self.scope.is_empty() {
            return Err(eyre::eyre!("live reviews require explicit --scope"));
        }
        if !self.working_tree
            && (!self.scope.is_empty() || !self.exclude.is_empty() || self.tracked_only)
        {
            return Err(eyre::eyre!(
                "--scope/--exclude/--tracked-only require --working-tree"
            ));
        }
        if self.branch.trim().is_empty() {
            return Err(eyre::eyre!("release-review branch/lane must not be blank"));
        }
        Ok(())
    }

    pub(super) fn invoke_ledger_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        self.validate_ledger_source()?;
        let requested = self.repository_root.as_ref().map_or_else(
            || invocation_dir.to_owned(),
            |p| resolve_path(invocation_dir, p),
        );
        let cancellation = CancellationToken::new();
        let budget = CaptureBudget::with_timeout(&cancellation, Duration::from_secs(10));
        budget.check()?;
        let repo = open_review_repository(&requested)?;
        let root = canonicalize(
            repo.workdir()
                .ok_or_else(|| eyre::eyre!("review requires a working tree"))?,
        )?;
        let resolve_commit = |revision: &str| -> eyre::Result<String> {
            budget.check()?;
            let id = repo
                .rev_parse_single(revision)?
                .object()?
                .peel_to_kind(Kind::Commit)?
                .id;
            budget.check()?;
            Ok(id.to_string())
        };
        let before = resolve_commit(&self.before)?;
        let after = self.candidate.as_deref().map(resolve_commit).transpose()?;
        let output = resolve_output_path(invocation_dir, &root, &self.file)?;
        let evidence = output
            .strip_prefix(&root)?
            .to_string_lossy()
            .replace('\\', "/");
        let mut exclusions = self.exclude;
        if !exclusions.contains(&evidence) {
            exclusions.push(evidence);
        }
        let after_kind = if self.working_tree {
            "working_tree"
        } else {
            "git"
        }
        .to_owned();
        let created = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let id = format!(
            "release-review:{}",
            sha256(
                format!(
                    "sfm.release-review/3:new\0{}\0{created}\0{}",
                    output.display(),
                    process_id()
                )
                .as_bytes()
            )
        );
        let ledger = ReviewLedger::new(
            id.clone(),
            format!(
                "Release review · {} · {} → {}",
                self.branch,
                before,
                after.as_deref().unwrap_or("live working tree")
            ),
            vec![TargetLane {
                id: self.branch,
                repository_id: "sfm".into(),
                root_hint: ".".into(),
                before_commit: before,
                after_commit: after,
                after_kind: after_kind.clone(),
                scope_paths: if self.working_tree {
                    self.scope
                } else {
                    vec![".".into()]
                },
                excluded_paths: exclusions,
                include_untracked: !self.tracked_only,
            }],
        );
        let encoded = to_json(&ledger)?;
        write_new_atomically(&output, encoded.as_bytes())?;
        Ok(CliOutput::facet(ReviewLedgerCreateOutput {
            schema: "sfm.release-review-create/3".into(),
            file: output.to_string_lossy().into_owned(),
            review_id: id,
            byte_count: encoded.len(),
            after_kind,
        }))
    }

    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        self.invoke_with_cancellation(invocation_dir, &CancellationToken::new())
    }

    pub(super) fn invoke_with_cancellation(
        self,
        invocation_dir: &Path,
        cancellation: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        if self.working_tree == self.candidate.is_some() {
            return Err(eyre::eyre!(
                "choose exactly one of --candidate <revision> or --working-tree"
            ));
        }
        if !self.working_tree
            && (!self.scope.is_empty() || !self.exclude.is_empty() || self.tracked_only)
        {
            return Err(eyre::eyre!(
                "--scope/--exclude/--tracked-only require --working-tree"
            ));
        }
        cancellation.bail_if_cancelled()?;
        if self.branch.trim().is_empty() {
            return Err(eyre::eyre!("release-review branch/lane must not be blank"));
        }
        let requested_root = self.repository_root.as_ref().map_or_else(
            || invocation_dir.to_owned(),
            |path| resolve_path(invocation_dir, path),
        );
        let repository_root = canonicalize(&requested_root).wrap_err_with(|| {
            format!(
                "could not resolve Git repository root {}",
                requested_root.display()
            )
        })?;
        let output = resolve_output_path(invocation_dir, &repository_root, &self.file)?;
        let review_evidence_path = output
            .strip_prefix(&repository_root)
            .wrap_err("release-review output is outside its authorized repository")?
            .to_string_lossy()
            .replace('\\', "/");

        if self.working_tree {
            return self.capture_working_tree(
                repository_root,
                &output,
                review_evidence_path,
                cancellation,
            );
        }
        let candidate = self
            .candidate
            .as_deref()
            .ok_or_else(|| eyre::eyre!("candidate commit is required for a Git review"))?;

        let domain = release_review_git::produce_git_review_domain(
            &repository_root,
            &self.before,
            candidate,
        )
        .map_err(|error| eyre::eyre!(error))?;
        let config = release_review_materialize::ReleaseReviewMaterializeConfig {
            repository_root: repository_root.clone(),
            lane_id: self.branch.clone(),
            repository_id: "sfm".to_owned(),
            root_hint: ".".to_owned(),
            before_label: self.before.clone(),
            before_revision: domain.before.commit_id.clone(),
            after_label: candidate.to_owned(),
            candidate_revision: domain.candidate.commit_id.clone(),
            review_evidence_path,
        };
        let document = release_review_materialize::materialize_release_review(&domain, &config)?;
        let reconciliation =
            release_review_materialize::reconcile_materialization(&domain, &document)?;
        if !reconciliation.complete {
            return Err(eyre::eyre!(
                "release-review materialization did not reconcile completely"
            ));
        }
        let canonical = release_review_v1::to_canonical_json(&document)?;
        write_new_atomically(&output, canonical.as_bytes())?;
        let completion = release_review_v1::completion(&document)?;

        Ok(CliOutput::facet(ReviewSessionCreateOutput {
            schema: "sfm.release-review-create/1".to_owned(),
            file: output.to_string_lossy().into_owned(),
            lane_id: self.branch,
            before_label: self.before,
            before_commit: domain.before.commit_id,
            before_tree: domain.before.tree_id,
            candidate_label: candidate.to_owned(),
            candidate_commit: domain.candidate.commit_id,
            candidate_tree: domain.candidate.tree_id,
            raw_change_count: reconciliation.raw_change_count,
            raw_side_path_count: reconciliation.raw_side_path_count,
            review_unit_count: reconciliation.review_unit_count,
            represented_corpus_side_path_count: reconciliation.represented_corpus_side_path_count,
            explicitly_unsupported_corpus_side_path_count: reconciliation
                .explicitly_unsupported_corpus_side_path_count,
            reconciliation_complete: reconciliation.complete,
            completion_status: completion.status,
        }))
    }

    fn capture_working_tree(
        self,
        repository_root: PathBuf,
        output: &Path,
        evidence: String,
        cancellation: &CancellationToken,
    ) -> eyre::Result<CliOutput> {
        let config = WorkingTreeReviewConfig {
            repository_root,
            lane_id: self.branch.clone(),
            repository_id: "sfm".into(),
            before: self.before.clone(),
            scope_paths: self.scope,
            excluded_paths: self.exclude,
            include_untracked: !self.tracked_only,
            review_evidence_path: evidence,
        };
        let input = capture(&config, cancellation)?;
        let capture_id = input.capture.id.clone();
        let head = input.capture.observed_head_commit.clone();
        let captured_at = input.capture.captured_at_unix_ms;
        let scopes = input.capture.scope_paths.clone();
        let exclusions = input.capture.excluded_paths.clone();
        let document = materialize(&config, input)?;
        let canonical = release_review_v1::to_canonical_json(&document)?;
        let completion = release_review_v1::completion(&document)?;
        cancellation.bail_if_cancelled()?;
        write_new_atomically(output, canonical.as_bytes())?;
        Ok(CliOutput::facet(WorkingTreeReviewCreateOutput {
            schema: "sfm.release-review-create/2".into(),
            file: output.to_string_lossy().into_owned(),
            lane_id: self.branch,
            before_label: self.before,
            before_commit: document.repository_bindings[0].before_commit.clone(),
            candidate_source_kind: "working_tree_capture".into(),
            candidate_id: capture_id,
            observed_head_commit: head,
            captured_at_unix_ms: captured_at,
            scope_paths: scopes,
            excluded_paths: exclusions,
            include_untracked: !self.tracked_only,
            raw_change_count: document.review_units.len(),
            review_unit_count: document.review_units.len(),
            represented_corpus_side_path_count: document
                .corpus_documents
                .iter()
                .filter(|c| c.materialization == release_review_v1::MaterializationV1::Complete)
                .count(),
            explicitly_unsupported_corpus_side_path_count: document
                .corpus_documents
                .iter()
                .filter(|c| c.materialization != release_review_v1::MaterializationV1::Complete)
                .count(),
            reconciliation_complete: true,
            completion_status: completion.status,
        }))
    }
}
