//! Read-only, commit-pinned Git domain production for release review.
//!
//! Resolve both revisions before comparing their trees and blobs through gix.
//! The candidate tree supplies file attributes even when the worktree is on a different revision.

use crate::git_read::working_tree_status;
use gix::attrs::StateRef;
use gix::bstr::BStr;
use gix::diff::Options;
use gix::diff::Rewrites;
use gix::diff::blob::pipeline::Mode;
use gix::diff::blob::pipeline::WorktreeRoots;
use gix::diff::resource_cache;
use gix::diff::tree::State;
use gix::diff::tree_with_rewrites;
use gix::discover::Error as DiscoverError;
use gix::object::tree::EntryKind;
use gix::object::tree::EntryMode;
use gix::object::tree::diff::ChangeDetached;
use gix::path::try_from_byte_slice;
use gix::status::UntrackedFiles;
use gix::traverse::commit::topo::Builder;
use gix::traverse::commit::topo::Sorting;
use gix::worktree::stack::state::attributes::Source;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::{self};
use std::io::Error as IoError;
use std::ops::ControlFlow;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Git similarity scores are whole percentages, and the clamped fraction gives a value in 0..=100."
)]
fn similarity_percent(similarity: f32) -> u8 {
    (similarity.clamp(0.0, 1.0) * 100.0) as u8
}

pub(crate) fn open_review_repository(root: &Path) -> Result<gix::Repository, Box<DiscoverError>> {
    let mut repository = gix::discover(root)?;
    // Release review must read the object named by each pinned ID even when
    // the local repository has a refs/replace override.
    repository.objects.ignore_replacements = true;
    Ok(repository)
}

pub(crate) fn read_pinned_blob(
    tree: &gix::Tree<'_>,
    path: &[u8],
    expected: &str,
    limit: Option<u64>,
) -> eyre::Result<Option<Vec<u8>>> {
    let Some(entry) = tree.lookup_entry(path.split(|byte| *byte == b'/'))? else {
        return Ok(None);
    };
    let id = entry.id();
    if id.to_string() != expected {
        return Ok(None);
    }
    if let Some(limit) = limit {
        let Some(header) = id.try_header()? else {
            return Ok(None);
        };
        eyre::ensure!(
            header.size() <= limit,
            "historical Git blob exceeds {limit} bytes"
        );
    }
    Ok(id
        .try_object()?
        .and_then(|object| object.try_into_blob().ok())
        .map(|mut blob| blob.take_data()))
}

pub const GIT_DOMAIN_SCHEMA: &str = "sfm.release-review.git-domain/1";
pub const AMBIENT_REPOSITORY_RELATIONSHIP_SCHEMA: &str =
    "sfm.release-review.ambient-repository-relationship/1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitReviewDomain {
    pub schema: &'static str,
    pub repository_root: PathBuf,
    pub before: ResolvedGitRevision,
    pub candidate: ResolvedGitRevision,
    pub changes: Vec<GitDomainChange>,
    pub units: Vec<GitReviewUnit>,
    pub reconciliation: GitReconciliationReport,
}

impl GitReviewDomain {
    /// Keep complete change records and rebuild all dependent reconciliation evidence.
    pub(crate) fn retain_changes(&mut self, keep: impl FnMut(&GitDomainChange) -> bool) {
        self.changes.retain(keep);
        let retained: BTreeSet<_> = self
            .changes
            .iter()
            .map(|change| change.change_id.as_str())
            .collect();
        self.units
            .retain(|unit| retained.contains(unit.change_id.as_str()));
        self.reconciliation = reconcile(&self.changes, &self.units);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvedGitRevision {
    pub requested: String,
    pub commit_id: String,
    pub tree_id: String,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct GitPath {
    bytes: Vec<u8>,
}

impl GitPath {
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn as_utf8(&self) -> Option<&str> {
        from_utf8(&self.bytes).ok()
    }

    #[must_use]
    pub fn display_lossy(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

impl Display for GitPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display_lossy())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitDomainChange {
    pub change_id: String,
    pub status: GitChangeStatus,
    pub old_path: Option<GitPath>,
    pub new_path: Option<GitPath>,
    pub old_mode: Option<String>,
    pub new_mode: Option<String>,
    pub old_blob_id: Option<String>,
    pub new_blob_id: Option<String>,
    pub numstat: Option<GitNumstat>,
    pub hunks: Vec<GitHunkRange>,
    pub unit_ids: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitChangeStatus {
    pub kind: GitChangeKind,
    pub raw: String,
    pub similarity_percent: Option<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GitChangeKind {
    Added,
    Deleted,
    Modified,
    Renamed,
    Copied,
    TypeChanged,
    Unsupported,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitNumstat {
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub binary: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitHunkRange {
    pub before_start: u64,
    pub before_lines: u64,
    pub candidate_start: u64,
    pub candidate_lines: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitReviewUnit {
    pub unit_id: String,
    pub change_id: String,
    pub old_path: Option<GitPath>,
    pub new_path: Option<GitPath>,
    pub kind: GitReviewUnitKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GitReviewUnitKind {
    TextHunk(GitHunkRange),
    FileChange,
    BinaryFile,
    ExplicitlyUnsupported { reason: String },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitReconciliationReport {
    pub raw_change_count: usize,
    /// Counts old and candidate paths separately.  An in-place modification
    /// therefore contributes two side-qualified paths, while an add/delete
    /// contributes one and makes its absent side explicit on the change.
    pub raw_side_path_count: usize,
    pub represented_side_path_count: usize,
    pub explicitly_unsupported_side_path_count: usize,
    pub unreconciled_side_path_count: usize,
    pub paths: Vec<GitReconciledPath>,
    pub complete: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitReconciledPath {
    pub change_id: String,
    pub side: GitRevisionSide,
    pub path: GitPath,
    pub disposition: GitReconciliationDisposition,
    pub unit_ids: Vec<String>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum GitRevisionSide {
    Before,
    Candidate,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GitReconciliationDisposition {
    Represented,
    ExplicitlyUnsupported,
}

/// The relationship between a review document's immutable candidate commit
/// and the repository commit currently named by `HEAD`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AmbientRepositoryRelationshipKind {
    /// Ambient `HEAD` is exactly the review document's candidate commit.
    Exact,
    /// Ambient `HEAD` descends from the candidate and every path touched by
    /// every intervening commit is an explicitly permitted review-evidence
    /// path.
    ReviewEvidenceOnly,
    /// The candidate cannot be proven to be the ambient ancestor, or at least
    /// one intervening commit touches a path outside the evidence allow-list.
    SourceAffectingDivergence,
}

/// A deterministic path witness emitted by ambient-repository classification.
///
/// Git paths are byte strings.  The hexadecimal form is authoritative even
/// when a path cannot be represented as UTF-8; the display form exists for
/// human diagnostics only.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmbientGitPathWitness {
    pub utf8: Option<String>,
    pub display: String,
    pub bytes_hex: String,
}

/// One stable diagnostic explaining the ambient relationship decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmbientRepositoryDiagnostic {
    pub code: String,
    pub message: String,
}

/// Read-only evidence for classifying an ambient checkout against one
/// repository binding in a portable release-review document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AmbientRepositoryRelationship {
    pub schema: &'static str,
    pub repository_root: String,
    pub candidate_commit: String,
    pub ambient_head: Option<String>,
    pub classification: AmbientRepositoryRelationshipKind,
    pub candidate_is_ancestor: Option<bool>,
    pub intervening_commits: Vec<String>,
    pub permitted_review_evidence_paths: Vec<String>,
    pub changed_paths: Vec<AmbientGitPathWitness>,
    pub source_affecting_paths: Vec<AmbientGitPathWitness>,
    pub diagnostics: Vec<AmbientRepositoryDiagnostic>,
}

/// Separate from commit ancestry: equal HEAD does not imply a clean worktree.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkingTreeEvidence {
    pub schema: &'static str,
    pub checked_at_unix_millis: u128,
    pub head: Option<String>,
    /// None means the probe failed or exceeded its publication budget.
    pub source_dirty: Option<bool>,
    pub changes: Vec<WorkingTreeChange>,
    pub diagnostics: Vec<AmbientRepositoryDiagnostic>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkingTreeChange {
    pub index_status: char,
    pub worktree_status: char,
    pub path: AmbientGitPathWitness,
    pub previous_path: Option<AmbientGitPathWitness>,
    pub review_evidence_only: bool,
}

/// Read-only status, preserving byte-addressed paths and rename endpoints.
/// A probe is evidence at a time, not a promise that the filesystem stays frozen.
#[must_use]
pub fn inspect_working_tree(
    repository_root: &Path,
    review_evidence_paths: &[String],
) -> WorkingTreeEvidence {
    let checked_at_unix_millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis());
    let failed = |message: String| WorkingTreeEvidence {
        schema: "sfm.release-review.working-tree-evidence/1",
        checked_at_unix_millis,
        head: None,
        source_dirty: None,
        changes: Vec::new(),
        diagnostics: vec![AmbientRepositoryDiagnostic {
            code: "working-tree.unavailable".to_owned(),
            message,
        }],
    };
    let inspect = || -> Result<WorkingTreeEvidence, GitDomainError> {
        let repo = open_review_repository(repository_root)
            .map_err(|error| git_error("opening working tree", error))?;
        let before = resolve_revision(&repo, "HEAD")?;
        let changes = working_tree_status(&repo, UntrackedFiles::Files, review_evidence_paths)
            .map_err(|error| git_error("inspecting staged, unstaged and untracked paths", error))?;
        let after = resolve_revision(&repo, "HEAD")?;
        if before.commit_id != after.commit_id {
            return Err(GitDomainError::Invariant {
                detail: "HEAD changed during the working-tree probe; retry".to_owned(),
            });
        }
        Ok(WorkingTreeEvidence {
            schema: "sfm.release-review.working-tree-evidence/1",
            checked_at_unix_millis,
            head: Some(after.commit_id),
            source_dirty: Some(changes.iter().any(|change| !change.review_evidence_only)),
            changes,
            diagnostics: Vec::new(),
        })
    };
    inspect().unwrap_or_else(|error| failed(error.to_string()))
}

/// Porcelain v1 -z has an XY prefix, an unquoted destination, then the old
/// path for rename/copy entries. Whitespace and newlines belong to the path.
/// # Errors
/// Rejects malformed or truncated porcelain status records instead of reporting a clean tree.
pub fn parse_working_tree_status(
    bytes: &[u8],
    review_evidence_paths: &[String],
) -> Result<Vec<WorkingTreeChange>, GitDomainError> {
    let mut cursor = NulCursor::new(bytes);
    let mut changes = Vec::new();
    let permitted = |path: &[u8]| {
        review_evidence_paths
            .iter()
            .any(|value| value.as_bytes() == path)
    };
    while let Some(record) = cursor.next("working-tree status")? {
        if record.len() < 4
            || record[2] != b' '
            || !b" MTADRCU?!".contains(&record[0])
            || !b" MTADRCU?!".contains(&record[1])
        {
            return Err(GitDomainError::Parse {
                stream: "working-tree status",
                detail: "invalid XY/path record".to_owned(),
            });
        }
        if changes.len() >= 100_000 {
            return Err(GitDomainError::Invariant {
                detail: "working-tree status exceeds 100000 paths".to_owned(),
            });
        }
        let path = &record[3..];
        let previous = if record[..2].iter().any(|value| matches!(value, b'R' | b'C')) {
            Some(
                cursor
                    .next("working-tree rename source")?
                    .filter(|path| !path.is_empty())
                    .ok_or_else(|| GitDomainError::Parse {
                        stream: "working-tree status",
                        detail: "rename source is missing".to_owned(),
                    })?,
            )
        } else {
            None
        };
        changes.push(WorkingTreeChange {
            index_status: char::from(record[0]),
            worktree_status: char::from(record[1]),
            path: path_witness(&GitPath::from_bytes(path.to_vec())),
            previous_path: previous.map(|path| path_witness(&GitPath::from_bytes(path.to_vec()))),
            review_evidence_only: permitted(path) && previous.is_none_or(permitted),
        });
    }
    changes.sort_by(|left, right| left.path.bytes_hex.cmp(&right.path.bytes_hex));
    Ok(changes)
}

#[derive(Debug)]
pub enum GitDomainError {
    Io {
        operation: String,
        source: IoError,
    },
    Git {
        operation: String,
        status_code: Option<i32>,
        stderr: String,
    },
    Parse {
        stream: &'static str,
        detail: String,
    },
    Invariant {
        detail: String,
    },
}

impl Display for GitDomainError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation, source } => {
                write!(f, "{operation} failed: {source}")
            }
            Self::Git {
                operation,
                status_code: Some(code),
                stderr,
            } => write!(f, "{operation} failed with status {code}: {stderr}"),
            Self::Git {
                operation,
                status_code: None,
                stderr,
            } => write!(f, "{operation} failed: {stderr}"),
            Self::Parse { stream, detail } => {
                write!(f, "could not parse Git {stream}: {detail}")
            }
            Self::Invariant { detail } => f.write_str(detail),
        }
    }
}

impl Error for GitDomainError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Git { .. } | Self::Parse { .. } | Self::Invariant { .. } => None,
        }
    }
}

/// Classify ambient `HEAD` against a release-review candidate using committed
/// Git history rather than worktree cleanliness or an endpoint-only diff.
///
/// Every commit reachable from ambient `HEAD` but not from the candidate is
/// inspected.  Consequently, changing a source path and reverting it in a
/// later commit still produces `SourceAffectingDivergence` rather than being
/// hidden by an empty endpoint diff.  Git failures are converted into an
/// explicit fail-closed report so callers can render deterministic status
/// evidence instead of losing the classification behind an opaque error.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the fail-closed classification branches stay together so every Git failure maps visibly to one report"
)]
pub fn classify_ambient_repository_relationship(
    repository_root: &Path,
    candidate_commit: &str,
    review_evidence_paths: &[String],
) -> AmbientRepositoryRelationship {
    let repository_root_text = repository_root.to_string_lossy().into_owned();
    let mut permitted_review_evidence_paths = review_evidence_paths.to_vec();
    permitted_review_evidence_paths.sort();
    permitted_review_evidence_paths.dedup();

    let failed =
        |ambient_head: Option<String>, code: &str, message: String| AmbientRepositoryRelationship {
            schema: AMBIENT_REPOSITORY_RELATIONSHIP_SCHEMA,
            repository_root: repository_root_text.clone(),
            candidate_commit: candidate_commit.to_owned(),
            ambient_head,
            classification: AmbientRepositoryRelationshipKind::SourceAffectingDivergence,
            candidate_is_ancestor: None,
            intervening_commits: Vec::new(),
            permitted_review_evidence_paths: permitted_review_evidence_paths.clone(),
            changed_paths: Vec::new(),
            source_affecting_paths: Vec::new(),
            diagnostics: vec![AmbientRepositoryDiagnostic {
                code: code.to_owned(),
                message,
            }],
        };

    let repo = match open_review_repository(repository_root) {
        Ok(repo) if repo.workdir().is_some() => repo,
        Ok(_) => {
            return failed(
                None,
                "ambient.repository-unavailable",
                "ambient repository has no working tree".to_owned(),
            );
        }
        Err(error) => {
            return failed(
                None,
                "ambient.repository-unavailable",
                format!("could not locate ambient Git repository: {error}"),
            );
        }
    };

    let candidate = match resolve_revision(&repo, candidate_commit) {
        Ok(candidate) => candidate,
        Err(error) => {
            return failed(
                None,
                "ambient.candidate-unavailable",
                format!("candidate commit is unavailable in the ambient repository: {error}"),
            );
        }
    };
    let ambient = match resolve_revision(&repo, "HEAD") {
        Ok(ambient) => ambient,
        Err(error) => {
            return failed(
                None,
                "ambient.head-unavailable",
                format!("ambient HEAD is unavailable: {error}"),
            );
        }
    };

    if ambient.commit_id == candidate.commit_id {
        return AmbientRepositoryRelationship {
            schema: AMBIENT_REPOSITORY_RELATIONSHIP_SCHEMA,
            repository_root: repository_root_text,
            candidate_commit: candidate.commit_id,
            ambient_head: Some(ambient.commit_id),
            classification: AmbientRepositoryRelationshipKind::Exact,
            candidate_is_ancestor: Some(true),
            intervening_commits: Vec::new(),
            permitted_review_evidence_paths,
            changed_paths: Vec::new(),
            source_affecting_paths: Vec::new(),
            diagnostics: vec![AmbientRepositoryDiagnostic {
                code: "ambient.head-exact".to_owned(),
                message: "ambient HEAD equals the pinned candidate commit".to_owned(),
            }],
        };
    }

    let ancestor = match is_ancestor(&repo, &candidate.commit_id, &ambient.commit_id) {
        Ok(ancestor) => ancestor,
        Err(error) => {
            return failed(
                Some(ambient.commit_id),
                "ambient.ancestor-check-failed",
                error.to_string(),
            );
        }
    };
    if !ancestor {
        return AmbientRepositoryRelationship {
            schema: AMBIENT_REPOSITORY_RELATIONSHIP_SCHEMA,
            repository_root: repository_root_text,
            candidate_commit: candidate.commit_id,
            ambient_head: Some(ambient.commit_id),
            classification: AmbientRepositoryRelationshipKind::SourceAffectingDivergence,
            candidate_is_ancestor: Some(false),
            intervening_commits: Vec::new(),
            permitted_review_evidence_paths,
            changed_paths: Vec::new(),
            source_affecting_paths: Vec::new(),
            diagnostics: vec![AmbientRepositoryDiagnostic {
                code: "ambient.non-descendant".to_owned(),
                message: "ambient HEAD does not descend from the pinned candidate commit"
                    .to_owned(),
            }],
        };
    }

    let intervening_commits =
        match intervening_commits(&repo, &candidate.commit_id, &ambient.commit_id) {
            Ok(commits) => commits,
            Err(error) => {
                return failed(
                    Some(ambient.commit_id),
                    "ambient.history-unavailable",
                    format!("could not enumerate intervening commits: {error}"),
                );
            }
        };
    let changed_git_paths = match paths_touched_by_commits(&repo, &intervening_commits) {
        Ok(paths) => paths,
        Err(error) => {
            return failed(
                Some(ambient.commit_id),
                "ambient.changed-paths-unavailable",
                format!("could not enumerate intervening changed paths: {error}"),
            );
        }
    };
    let permitted_bytes = permitted_review_evidence_paths
        .iter()
        .map(String::as_bytes)
        .collect::<BTreeSet<_>>();
    let source_affecting_git_paths = changed_git_paths
        .iter()
        .filter(|path| !permitted_bytes.contains(path.as_bytes()))
        .cloned()
        .collect::<Vec<_>>();
    let changed_paths = changed_git_paths
        .iter()
        .map(path_witness)
        .collect::<Vec<_>>();
    let source_affecting_paths = source_affecting_git_paths
        .iter()
        .map(path_witness)
        .collect::<Vec<_>>();
    let classification = if source_affecting_paths.is_empty() {
        AmbientRepositoryRelationshipKind::ReviewEvidenceOnly
    } else {
        AmbientRepositoryRelationshipKind::SourceAffectingDivergence
    };
    let diagnostics = if source_affecting_paths.is_empty() {
        vec![AmbientRepositoryDiagnostic {
            code: "ambient.review-evidence-only".to_owned(),
            message: format!(
                "{} intervening commit(s) touched only permitted review-evidence paths",
                intervening_commits.len()
            ),
        }]
    } else {
        vec![AmbientRepositoryDiagnostic {
            code: "ambient.source-affecting-paths".to_owned(),
            message: format!(
                "{} intervening path(s) are outside review_evidence_paths",
                source_affecting_paths.len()
            ),
        }]
    };

    AmbientRepositoryRelationship {
        schema: AMBIENT_REPOSITORY_RELATIONSHIP_SCHEMA,
        repository_root: repository_root_text,
        candidate_commit: candidate.commit_id,
        ambient_head: Some(ambient.commit_id),
        classification,
        candidate_is_ancestor: Some(true),
        intervening_commits,
        permitted_review_evidence_paths,
        changed_paths,
        source_affecting_paths,
        diagnostics,
    }
}

fn git_error(operation: &str, error: impl Display) -> GitDomainError {
    GitDomainError::Git {
        operation: operation.to_owned(),
        status_code: None,
        stderr: error.to_string(),
    }
}

fn is_ancestor(repo: &gix::Repository, candidate: &str, head: &str) -> eyre::Result<bool> {
    let candidate = gix::ObjectId::from_hex(candidate.as_bytes())?;
    let head = gix::ObjectId::from_hex(head.as_bytes())?;
    for commit in repo.rev_walk([head]).all()? {
        if commit?.id == candidate {
            return Ok(true);
        }
    }
    Ok(false)
}

fn intervening_commits(
    repo: &gix::Repository,
    candidate: &str,
    head: &str,
) -> eyre::Result<Vec<String>> {
    let candidate = gix::ObjectId::from_hex(candidate.as_bytes())?;
    let head = gix::ObjectId::from_hex(head.as_bytes())?;
    let walk = Builder::from_iters(&repo.objects, [head], Some([candidate]))
        .sorting(Sorting::TopoOrder)
        .build()?;
    let mut commits = walk
        .map(|entry| entry.map(|info| info.id.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    commits.reverse();
    Ok(commits)
}

fn paths_touched_by_commits(
    repo: &gix::Repository,
    commits: &[String],
) -> eyre::Result<Vec<GitPath>> {
    let mut paths = BTreeSet::new();
    let mut options = Options::default();
    options.track_path().track_rewrites(None);
    for id in commits {
        let commit = repo.find_commit(gix::ObjectId::from_hex(id.as_bytes())?)?;
        let tree = commit.tree()?;
        let mut parents = commit
            .parent_ids()
            .map(|id| repo.find_commit(id)?.tree().map_err(eyre::Report::from))
            .collect::<eyre::Result<Vec<_>>>()?;
        if parents.is_empty() {
            parents.push(repo.empty_tree());
        }
        for parent in parents {
            for change in repo.diff_tree_to_tree(&parent, &tree, options)? {
                if !change.entry_mode().is_tree() {
                    paths.insert(GitPath::from_bytes(change.location().to_vec()));
                }
            }
        }
    }
    Ok(paths.into_iter().collect())
}

pub(crate) fn path_witness(path: &GitPath) -> AmbientGitPathWitness {
    AmbientGitPathWitness {
        utf8: path.as_utf8().map(str::to_owned),
        display: path.display_lossy(),
        bytes_hex: hex_bytes(path.as_bytes()),
    }
}

fn hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

/// Produce a deterministic, read-only review domain for two explicit Git
/// commit-ish values.
///
/// The comparison enables rename and copy detection at a fixed 50% threshold,
/// with no rename limit, and pins attribute lookup to the candidate commit.
/// Git configuration cannot substitute an external diff or text converter.
///
/// # Errors
///
/// Returns a structured error when Git cannot resolve either revision, emit
/// the required read-only diff streams, or when those streams cannot be
/// reconciled into a complete review domain.
pub fn produce_git_review_domain(
    repository_root: &Path,
    before: &str,
    candidate: &str,
) -> Result<GitReviewDomain, GitDomainError> {
    let repository_root = repository_root.to_path_buf();
    let repo = open_review_repository(&repository_root)
        .map_err(|error| git_error("opening review repository", error))?;
    let before = resolve_revision(&repo, before)?;
    let candidate = resolve_revision(&repo, candidate)?;
    let raw_changes = tree_changes(&repo, &before.tree_id, &candidate.tree_id)
        .map_err(|error| git_error("comparing review trees and blobs", error))?;

    let mut changes = build_changes(&before.tree_id, &candidate.tree_id, raw_changes);
    changes.sort_by(compare_changes);
    let units = build_units(&mut changes);
    let reconciliation = reconcile(&changes, &units);
    if !reconciliation.complete {
        return Err(GitDomainError::Invariant {
            detail: format!(
                "Git review reconciliation left {} side-qualified paths without a disposition",
                reconciliation.unreconciled_side_path_count
            ),
        });
    }

    Ok(GitReviewDomain {
        schema: GIT_DOMAIN_SCHEMA,
        repository_root,
        before,
        candidate,
        changes,
        units,
        reconciliation,
    })
}

fn resolve_revision(
    repo: &gix::Repository,
    requested: &str,
) -> Result<ResolvedGitRevision, GitDomainError> {
    if requested.is_empty() {
        return Err(GitDomainError::Parse {
            stream: "revision",
            detail: "commit-ish must not be empty".to_owned(),
        });
    }
    let commit = repo
        .rev_parse_single(requested)
        .map_err(|error| git_error("resolving commit-ish", error))?
        .object()
        .map_err(|error| git_error("opening commit-ish", error))?
        .peel_to_commit()
        .map_err(|error| git_error("peeling commit-ish", error))?;
    Ok(ResolvedGitRevision {
        requested: requested.to_owned(),
        commit_id: commit.id.to_string(),
        tree_id: commit
            .tree_id()
            .map_err(|error| git_error("reading commit tree", error))?
            .to_string(),
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RawChange {
    status: GitChangeStatus,
    old_path: Option<GitPath>,
    new_path: Option<GitPath>,
    old_mode: Option<String>,
    new_mode: Option<String>,
    old_blob_id: Option<String>,
    new_blob_id: Option<String>,
    numstat: Option<GitNumstat>,
    hunks: Vec<GitHunkRange>,
}

fn tree_changes(
    repo: &gix::Repository,
    before: &str,
    candidate: &str,
) -> eyre::Result<Vec<RawChange>> {
    use gix::diff::rewrites::Copies;
    use gix::diff::rewrites::CopySource;
    let before = repo.find_tree(gix::ObjectId::from_hex(before.as_bytes())?)?;
    let candidate = repo.find_tree(gix::ObjectId::from_hex(candidate.as_bytes())?)?;
    let candidate_index = repo.index_from_tree(&candidate.id)?;
    let attributes = repo.attributes_only(&candidate_index, Source::IdMapping)?;
    let mut cache = resource_cache(
        repo,
        Mode::ToGit,
        attributes.detach(),
        WorktreeRoots::default(),
    )?;
    let mut options = Options::default();
    options.track_path().track_rewrites(Some(Rewrites {
        percentage: Some(0.5),
        copies: Some(Copies {
            source: CopySource::FromSetOfModifiedFilesAndAllSources,
            percentage: Some(0.5),
        }),
        limit: 0,
        track_empty: true,
    }));
    let mut native_changes = Vec::new();
    tree_with_rewrites(
        gix::objs::TreeRefIter::from_bytes(&before.data, before.id.kind()),
        gix::objs::TreeRefIter::from_bytes(&candidate.data, candidate.id.kind()),
        &mut cache,
        &mut State::default(),
        &repo.objects,
        |change| -> Result<_, Infallible> {
            native_changes.push(change.into_owned());
            Ok(ControlFlow::Continue(()))
        },
        options.into(),
    )?;
    let mut attributes = gix::AttributeStack::new(cache.attr_stack, repo);
    let mut selected = attributes.selected_attribute_matches(["diff"]);
    let mut changes = Vec::with_capacity(native_changes.len());
    for change in native_changes {
        if change.entry_mode().is_tree() {
            continue;
        }
        // The attribute stack requires a native filesystem path. Git objects can also
        // name files that the host cannot represent. Retain those bytes as an unsupported path.
        if try_from_byte_slice(change.location()).is_err() {
            changes.push(blob_change(repo, &change, None)?);
            continue;
        }
        attributes
            .at_entry(change.location(), None)?
            .matching_attributes(&mut selected);
        let binary =
            selected
                .iter_selected()
                .next()
                .and_then(|matched| match matched.assignment.state {
                    StateRef::Set => Some(false),
                    StateRef::Unset => Some(true),
                    StateRef::Value(driver) => {
                        let driver = from_utf8(driver.as_bstr()).ok()?;
                        repo.config_snapshot()
                            .boolean(format!("diff.{driver}.binary").as_str())
                    }
                    StateRef::Unspecified => None,
                });
        changes.push(blob_change(repo, &change, binary)?);
    }
    Ok(changes)
}

type TreeEntry<'a> = (&'a BStr, EntryMode, gix::ObjectId);

fn diff_tree_entries(
    repo: &gix::Repository,
    old: Option<TreeEntry<'_>>,
    new: Option<TreeEntry<'_>>,
    binary: Option<bool>,
) -> eyre::Result<(GitNumstat, Vec<GitHunkRange>)> {
    let (numstat, hunks) = if old.zip(new).is_some_and(|(old, new)| old.2 == new.2) {
        (
            GitNumstat {
                additions: Some(0),
                deletions: Some(0),
                binary: false,
            },
            Vec::new(),
        )
    } else {
        let contents = |entry: Option<TreeEntry<'_>>| -> eyre::Result<Vec<u8>> {
            match entry {
                None => Ok(Vec::new()),
                Some((_, mode, id)) if mode.kind() == EntryKind::Commit => {
                    Ok(format!("Subproject commit {id}\n").into_bytes())
                }
                Some((_, _, id)) => Ok(repo.find_blob(id)?.take_data()),
            }
        };
        diff_blob_bytes(&contents(old)?, &contents(new)?, binary)
    };
    Ok((numstat, hunks))
}

fn blob_change(
    repo: &gix::Repository,
    change: &ChangeDetached,
    binary: Option<bool>,
) -> eyre::Result<RawChange> {
    use gix::object::tree::diff::ChangeDetached as Change;
    let (code, kind, score, old, new): (
        char,
        _,
        Option<u8>,
        Option<TreeEntry<'_>>,
        Option<TreeEntry<'_>>,
    ) = match change {
        Change::Addition {
            location,
            entry_mode,
            id,
            ..
        } => (
            'A',
            GitChangeKind::Added,
            None,
            None,
            Some((location.as_ref(), *entry_mode, *id)),
        ),
        Change::Deletion {
            location,
            entry_mode,
            id,
            ..
        } => (
            'D',
            GitChangeKind::Deleted,
            None,
            Some((location.as_ref(), *entry_mode, *id)),
            None,
        ),
        Change::Modification {
            location,
            previous_entry_mode,
            previous_id,
            entry_mode,
            id,
        } => {
            let (code, kind) =
                if previous_entry_mode.value() & 0o170_000 == entry_mode.value() & 0o170_000 {
                    ('M', GitChangeKind::Modified)
                } else {
                    ('T', GitChangeKind::TypeChanged)
                };
            (
                code,
                kind,
                None,
                Some((location.as_ref(), *previous_entry_mode, *previous_id)),
                Some((location.as_ref(), *entry_mode, *id)),
            )
        }
        Change::Rewrite {
            source_location,
            source_entry_mode,
            source_id,
            location,
            entry_mode,
            id,
            copy,
            diff,
            ..
        } => {
            let (code, kind) = if *copy {
                ('C', GitChangeKind::Copied)
            } else {
                ('R', GitChangeKind::Renamed)
            };
            let score = diff.map_or(100, |stats| similarity_percent(stats.similarity));
            (
                code,
                kind,
                Some(score),
                Some((source_location.as_ref(), *source_entry_mode, *source_id)),
                Some((location.as_ref(), *entry_mode, *id)),
            )
        }
    };
    let (numstat, hunks) = diff_tree_entries(repo, old, new, binary)?;
    Ok(RawChange {
        status: GitChangeStatus {
            kind,
            raw: score.map_or_else(|| code.to_string(), |percent| format!("{code}{percent:03}")),
            similarity_percent: score,
        },
        old_path: old.map(|(path, _, _)| GitPath::from_bytes(path.to_vec())),
        new_path: new.map(|(path, _, _)| GitPath::from_bytes(path.to_vec())),
        old_mode: old.map(|(_, mode, _)| format!("{mode:06o}")),
        new_mode: new.map(|(_, mode, _)| format!("{mode:06o}")),
        old_blob_id: old.map(|(_, _, id)| id.to_string()),
        new_blob_id: new.map(|(_, _, id)| id.to_string()),
        numstat: Some(numstat),
        hunks,
    })
}

fn diff_blob_bytes(
    before: &[u8],
    after: &[u8],
    binary: Option<bool>,
) -> (GitNumstat, Vec<GitHunkRange>) {
    use gix::diff::blob;
    if binary.unwrap_or_else(|| {
        [before, after]
            .into_iter()
            .any(|data| data.iter().take(8000).any(|byte| *byte == 0))
    }) {
        return (
            GitNumstat {
                additions: None,
                deletions: None,
                binary: true,
            },
            Vec::new(),
        );
    }
    let input = blob::InternedInput::new(before, after);
    let diff = blob::diff_with_slider_heuristics(blob::Algorithm::Myers, &input);
    let hunks = diff
        .hunks()
        .map(|hunk| GitHunkRange {
            before_start: u64::from(hunk.before.start) + u64::from(!hunk.before.is_empty()),
            before_lines: hunk.before.len() as u64,
            candidate_start: u64::from(hunk.after.start) + u64::from(!hunk.after.is_empty()),
            candidate_lines: hunk.after.len() as u64,
        })
        .collect::<Vec<_>>();
    let additions = hunks.iter().map(|hunk| hunk.candidate_lines).sum();
    let deletions = hunks.iter().map(|hunk| hunk.before_lines).sum();
    (
        GitNumstat {
            additions: Some(additions),
            deletions: Some(deletions),
            binary: false,
        },
        hunks,
    )
}

fn build_changes(
    before_tree_id: &str,
    candidate_tree_id: &str,
    raw_changes: Vec<RawChange>,
) -> Vec<GitDomainChange> {
    raw_changes
        .into_iter()
        .map(|change| {
            let change_id = stable_change_id(before_tree_id, candidate_tree_id, &change);
            GitDomainChange {
                change_id,
                status: change.status,
                old_path: change.old_path,
                new_path: change.new_path,
                old_mode: change.old_mode,
                new_mode: change.new_mode,
                old_blob_id: change.old_blob_id,
                new_blob_id: change.new_blob_id,
                numstat: change.numstat,
                hunks: change.hunks,
                unit_ids: Vec::new(),
            }
        })
        .collect()
}

fn compare_changes(left: &GitDomainChange, right: &GitDomainChange) -> Ordering {
    let left_path = left.new_path.as_ref().or(left.old_path.as_ref());
    let right_path = right.new_path.as_ref().or(right.old_path.as_ref());
    left_path
        .cmp(&right_path)
        .then_with(|| left.old_path.cmp(&right.old_path))
        .then_with(|| left.status.raw.cmp(&right.status.raw))
        .then_with(|| left.change_id.cmp(&right.change_id))
}

fn build_units(changes: &mut [GitDomainChange]) -> Vec<GitReviewUnit> {
    let mut units = Vec::new();
    for change in changes {
        let kinds = unit_kinds(change);
        for (ordinal, kind) in kinds.into_iter().enumerate() {
            let unit_id = stable_unit_id(&change.change_id, ordinal, &kind);
            change.unit_ids.push(unit_id.clone());
            units.push(GitReviewUnit {
                unit_id,
                change_id: change.change_id.clone(),
                old_path: change.old_path.clone(),
                new_path: change.new_path.clone(),
                kind,
            });
        }
    }
    units.sort_by(|left, right| left.unit_id.cmp(&right.unit_id));
    units
}

fn unit_kinds(change: &GitDomainChange) -> Vec<GitReviewUnitKind> {
    if matches!(change.status.kind, GitChangeKind::Unsupported) {
        return vec![GitReviewUnitKind::ExplicitlyUnsupported {
            reason: format!("unsupported raw Git status '{}'", change.status.raw),
        }];
    }
    let Some(numstat) = change.numstat.as_ref() else {
        return vec![GitReviewUnitKind::ExplicitlyUnsupported {
            reason: "raw change had no matching numstat record".to_owned(),
        }];
    };
    if numstat.binary {
        return vec![GitReviewUnitKind::BinaryFile];
    }
    if change.hunks.is_empty() {
        return vec![GitReviewUnitKind::FileChange];
    }
    change
        .hunks
        .iter()
        .cloned()
        .map(GitReviewUnitKind::TextHunk)
        .collect()
}

fn reconcile(changes: &[GitDomainChange], units: &[GitReviewUnit]) -> GitReconciliationReport {
    let mut paths = Vec::new();
    for change in changes {
        let change_units = units
            .iter()
            .filter(|unit| unit.change_id == change.change_id)
            .collect::<Vec<_>>();
        let unsupported_reason = change_units.iter().find_map(|unit| match &unit.kind {
            GitReviewUnitKind::ExplicitlyUnsupported { reason } => Some(reason.clone()),
            GitReviewUnitKind::TextHunk(_)
            | GitReviewUnitKind::FileChange
            | GitReviewUnitKind::BinaryFile => None,
        });
        let disposition = if unsupported_reason.is_some() {
            GitReconciliationDisposition::ExplicitlyUnsupported
        } else {
            GitReconciliationDisposition::Represented
        };
        let unit_ids = change_units
            .iter()
            .map(|unit| unit.unit_id.clone())
            .collect::<Vec<_>>();
        if let Some(path) = change.old_path.as_ref() {
            paths.push(GitReconciledPath {
                change_id: change.change_id.clone(),
                side: GitRevisionSide::Before,
                path: path.clone(),
                disposition: disposition.clone(),
                unit_ids: unit_ids.clone(),
                reason: unsupported_reason.clone(),
            });
        }
        if let Some(path) = change.new_path.as_ref() {
            paths.push(GitReconciledPath {
                change_id: change.change_id.clone(),
                side: GitRevisionSide::Candidate,
                path: path.clone(),
                disposition,
                unit_ids,
                reason: unsupported_reason,
            });
        }
    }
    paths.sort_by(|left, right| {
        left.side
            .cmp(&right.side)
            .then_with(|| left.path.cmp(&right.path))
            .then_with(|| left.change_id.cmp(&right.change_id))
    });
    let represented_side_path_count = paths
        .iter()
        .filter(|path| matches!(path.disposition, GitReconciliationDisposition::Represented))
        .count();
    let explicitly_unsupported_side_path_count = paths
        .iter()
        .filter(|path| {
            matches!(
                path.disposition,
                GitReconciliationDisposition::ExplicitlyUnsupported
            )
        })
        .count();
    let raw_side_path_count: usize = changes
        .iter()
        .map(|change| {
            usize::from(change.old_path.is_some()) + usize::from(change.new_path.is_some())
        })
        .sum();
    let reconciled = represented_side_path_count + explicitly_unsupported_side_path_count;
    let unreconciled_side_path_count = raw_side_path_count.saturating_sub(reconciled);
    GitReconciliationReport {
        raw_change_count: changes.len(),
        raw_side_path_count,
        represented_side_path_count,
        explicitly_unsupported_side_path_count,
        unreconciled_side_path_count,
        paths,
        complete: unreconciled_side_path_count == 0
            && changes.iter().all(|change| !change.unit_ids.is_empty()),
    }
}

fn stable_change_id(before_tree_id: &str, candidate_tree_id: &str, change: &RawChange) -> String {
    let mut hasher = StableHasher::new(b"sfm.release-review.git-change/1");
    hasher.field(before_tree_id.as_bytes());
    hasher.field(candidate_tree_id.as_bytes());
    hasher.field(change.status.raw.as_bytes());
    hasher.optional_text(change.old_mode.as_deref());
    hasher.optional_text(change.new_mode.as_deref());
    hasher.optional_text(change.old_blob_id.as_deref());
    hasher.optional_text(change.new_blob_id.as_deref());
    hasher.optional_path(change.old_path.as_ref());
    hasher.optional_path(change.new_path.as_ref());
    format!("git-change:blake3:{}", hasher.finish())
}

fn stable_unit_id(change_id: &str, ordinal: usize, kind: &GitReviewUnitKind) -> String {
    let mut hasher = StableHasher::new(b"sfm.release-review.git-unit/1");
    hasher.field(change_id.as_bytes());
    hasher.field(&ordinal.to_be_bytes());
    match kind {
        GitReviewUnitKind::TextHunk(range) => {
            hasher.field(b"text-hunk");
            hasher.field(&range.before_start.to_be_bytes());
            hasher.field(&range.before_lines.to_be_bytes());
            hasher.field(&range.candidate_start.to_be_bytes());
            hasher.field(&range.candidate_lines.to_be_bytes());
        }
        GitReviewUnitKind::FileChange => hasher.field(b"file-change"),
        GitReviewUnitKind::BinaryFile => hasher.field(b"binary-file"),
        GitReviewUnitKind::ExplicitlyUnsupported { reason } => {
            hasher.field(b"explicitly-unsupported");
            hasher.field(reason.as_bytes());
        }
    }
    format!("git-unit:blake3:{}", hasher.finish())
}

struct StableHasher {
    inner: blake3::Hasher,
}

impl StableHasher {
    fn new(domain: &[u8]) -> Self {
        let mut this = Self {
            inner: blake3::Hasher::new(),
        };
        this.field(domain);
        this
    }

    fn field(&mut self, bytes: &[u8]) {
        self.inner.update(&(bytes.len() as u64).to_be_bytes());
        self.inner.update(bytes);
    }

    fn optional_text(&mut self, value: Option<&str>) {
        match value {
            Some(value) => {
                self.field(b"some");
                self.field(value.as_bytes());
            }
            None => self.field(b"none"),
        }
    }

    fn optional_path(&mut self, value: Option<&GitPath>) {
        match value {
            Some(value) => {
                self.field(b"some");
                self.field(value.as_bytes());
            }
            None => self.field(b"none"),
        }
    }

    fn finish(self) -> String {
        self.inner.finalize().to_hex().to_string()
    }
}

struct NulCursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> NulCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn next(&mut self, description: &'static str) -> Result<Option<&'a [u8]>, GitDomainError> {
        if self.position == self.bytes.len() {
            return Ok(None);
        }
        let Some(relative_end) = self.bytes[self.position..]
            .iter()
            .position(|byte| *byte == 0)
        else {
            return Err(GitDomainError::Parse {
                stream: "NUL-delimited output",
                detail: format!("unterminated {description}"),
            });
        };
        let start = self.position;
        let end = start + relative_end;
        self.position = end + 1;
        Ok(Some(&self.bytes[start..end]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_myers_diff_preserves_empty_sides_binary_attributes_and_last_newlines() {
        let (stats, hunks) = diff_blob_bytes(b"", b"first\nsecond\n", None);
        assert_eq!(stats.additions, Some(2));
        assert_eq!(
            hunks,
            vec![GitHunkRange {
                before_start: 0,
                before_lines: 0,
                candidate_start: 1,
                candidate_lines: 2
            }]
        );
        assert!(diff_blob_bytes(b"before", b"after", Some(true)).0.binary);
        assert!(
            !diff_blob_bytes(b"before\0", b"after\0", Some(false))
                .0
                .binary
        );
        assert_eq!(
            diff_blob_bytes(b"newline", b"newline\n", None).0.deletions,
            Some(1)
        );
    }
}
