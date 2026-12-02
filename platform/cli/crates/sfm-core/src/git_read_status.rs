use crate::git_domain_error::GitDomainError;
use crate::git_read::GitPath;
use crate::git_read::WorkingTreeChange;
use crate::git_read::path_witness;
use gix::diff::Rewrites;
use gix::diff::index::ChangeRef;
use gix::dir::entry::Kind;
use gix::dir::entry::Status;
use gix::progress::Discard;
use gix::status::Item;
use gix::status::UntrackedFiles;
use gix::status::index_worktree::Item as WorktreeItem;
use gix::status::index_worktree::iter::Summary;
use gix::status::plumbing::index_as_worktree::Conflict;
use gix::status::plumbing::index_as_worktree::EntryStatus;
use gix::status::tree_index::TrackRenames;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

///
/// # Errors
/// Returns an error if Git cannot open or inspect the working tree.
pub fn working_tree_status(
    repo: &gix::Repository,
    untracked: UntrackedFiles,
    evidence_paths: &[String],
) -> eyre::Result<Vec<WorkingTreeChange>> {
    collect_status(
        repo,
        untracked,
        &[],
        evidence_paths,
        &Arc::default(),
        (100_000, usize::MAX),
        false,
    )
}

///
/// # Errors
/// Returns an error if Git cannot read the index, working tree, or commit.
pub fn working_tree_status_interruptible(
    repo: &gix::Repository,
    untracked: UntrackedFiles,
    literal_paths: &[String],
    interrupt: &Arc<AtomicBool>,
    max_records: usize,
    max_path_bytes: usize,
    ignore_submodules: bool,
) -> eyre::Result<Vec<WorkingTreeChange>> {
    collect_status(
        repo,
        untracked,
        literal_paths,
        &[],
        interrupt,
        (max_records, max_path_bytes),
        ignore_submodules,
    )
}

struct StatusColumns {
    index: char,
    worktree: char,
    previous: Option<Vec<u8>>,
    preserve_index_status: bool,
}

impl Default for StatusColumns {
    fn default() -> Self {
        Self {
            index: ' ',
            worktree: ' ',
            previous: None,
            preserve_index_status: false,
        }
    }
}

type StatusRecords = BTreeMap<(Vec<u8>, bool), StatusColumns>;

fn record_status(records: &mut StatusRecords, path: Vec<u8>, item: Item) -> eyre::Result<()> {
    match item {
        Item::TreeIndex(change) => {
            let columns = records.entry((path, false)).or_default();
            if columns.preserve_index_status {
                return Ok(());
            }
            columns.index = match change {
                ChangeRef::Addition { .. } => 'A',
                ChangeRef::Deletion { .. } => 'D',
                ChangeRef::Modification {
                    previous_entry_mode,
                    entry_mode,
                    ..
                } => {
                    if (previous_entry_mode.bits() ^ entry_mode.bits()) & 0o170_000 == 0 {
                        'M'
                    } else {
                        'T'
                    }
                }
                ChangeRef::Rewrite {
                    source_location,
                    copy,
                    ..
                } => {
                    columns.previous = Some(source_location.to_vec());
                    if copy { 'C' } else { 'R' }
                }
            };
        }
        Item::IndexWorktree(change) => {
            let Some(summary) = change.summary() else {
                return Ok(());
            };
            if let WorktreeItem::DirectoryContents { entry, .. } = &change {
                if entry.status != Status::Untracked {
                    return Ok(());
                }
                let mut path = path;
                if entry.disk_kind == Some(Kind::Directory) {
                    path.push(b'/');
                }
                records.insert(
                    (path, true),
                    StatusColumns {
                        index: '?',
                        worktree: '?',
                        ..StatusColumns::default()
                    },
                );
            } else {
                let columns = records.entry((path, false)).or_default();
                if let WorktreeItem::Modification {
                    status: EntryStatus::Conflict { summary, .. },
                    ..
                } = change
                {
                    (columns.index, columns.worktree) = match summary {
                        Conflict::BothDeleted => ('D', 'D'),
                        Conflict::AddedByUs => ('A', 'U'),
                        Conflict::DeletedByThem => ('U', 'D'),
                        Conflict::AddedByThem => ('U', 'A'),
                        Conflict::DeletedByUs => ('D', 'U'),
                        Conflict::BothAdded => ('A', 'A'),
                        Conflict::BothModified => ('U', 'U'),
                    };
                    columns.preserve_index_status = true;
                    columns.previous = None;
                } else {
                    columns.worktree = match summary {
                        Summary::Removed => 'D',
                        Summary::Modified => 'M',
                        Summary::TypeChange => 'T',
                        Summary::Added | Summary::IntentToAdd => 'A',
                        Summary::Renamed => 'R',
                        Summary::Copied => 'C',
                        Summary::Conflict => {
                            return Err(eyre::eyre!("missing Git conflict stages"));
                        }
                    };
                    if let WorktreeItem::Rewrite { source, .. } = change {
                        columns.previous = Some(source.rela_path().to_vec());
                    }
                    if summary == Summary::IntentToAdd {
                        columns.index = ' ';
                        columns.preserve_index_status = true;
                    }
                }
            }
        }
    }
    Ok(())
}

fn collect_status(
    repo: &gix::Repository,
    untracked: UntrackedFiles,
    literal_paths: &[String],
    evidence_paths: &[String],
    interrupt: &Arc<AtomicBool>,
    limits: (usize, usize),
    ignore_submodules: bool,
) -> eyre::Result<Vec<WorkingTreeChange>> {
    let evidence: BTreeSet<&[u8]> = evidence_paths.iter().map(String::as_bytes).collect();
    let patterns = literal_paths
        .iter()
        .map(|p| format!(":(top,literal){p}").into());
    let mut records = StatusRecords::new();
    let mut bytes = 0usize;
    super::validate_index_length(repo)?;
    let mut platform = repo.status(Discard)?;
    if ignore_submodules {
        platform = platform.index_worktree_submodules(None);
    }
    // Stream both status passes so the caller can stop at its row or byte limit.
    let iter = platform
        .index_worktree_options_mut(|options| options.thread_limit = Some(1))
        .untracked_files(untracked)
        .tree_index_track_renames(TrackRenames::Given(Rewrites::default()))
        .index_worktree_rewrites(None)
        .should_interrupt_owned(Arc::clone(interrupt))
        .into_iter(patterns)?;
    for item in iter {
        eyre::ensure!(
            !interrupt.load(Ordering::Relaxed),
            "working tree status interrupted"
        );
        let item = item?;
        let path = item.location().to_vec();
        let old_path_len = match &item {
            Item::TreeIndex(ChangeRef::Rewrite {
                source_location, ..
            }) => source_location.len(),
            Item::IndexWorktree(WorktreeItem::Rewrite { source, .. }) => source.rela_path().len(),
            _ => 0,
        };
        bytes = bytes
            .saturating_add(path.len())
            .saturating_add(old_path_len);
        eyre::ensure!(
            bytes <= limits.1,
            "working tree status exceeds path byte limit"
        );
        record_status(&mut records, path, item)?;
        eyre::ensure!(
            records.len() <= limits.0,
            "working tree status exceeds {} paths",
            limits.0
        );
    }
    eyre::ensure!(
        !interrupt.load(Ordering::Relaxed),
        "working tree status interrupted"
    );
    Ok(records
        .into_iter()
        .map(|((path, _), columns)| {
            let permitted = evidence.contains(path.as_slice())
                && columns
                    .previous
                    .as_deref()
                    .is_none_or(|old| evidence.contains(old));
            WorkingTreeChange {
                index_status: columns.index,
                worktree_status: columns.worktree,
                path: path_witness(&GitPath::from_bytes(path)),
                previous_path: columns
                    .previous
                    .map(|old| path_witness(&GitPath::from_bytes(old))),
                review_evidence_only: permitted,
            }
        })
        .collect())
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
    use crate::git_fixture;
    use std::fs;
    use std::process::Command;

    #[test]
    fn native_status_matches_git_for_staged_rename_and_recreated_path() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        git_fixture::init(root);
        fs::write(root.join("before"), "rename this\n")?;
        fs::write(root.join("removed"), "delete this\n")?;
        git_fixture::stage(root, ".");
        git_fixture::commit(root, "base");
        fs::rename(root.join("before"), root.join("after"))?;
        fs::remove_file(root.join("removed"))?;
        git_fixture::stage(root, ".");
        fs::write(root.join("removed"), "untracked replacement\n")?;
        fs::write(root.join("after"), "unstaged modification\n")?;
        let evidence = ["after".to_owned()];
        let repo = gix::open(root)?;
        let actual = working_tree_status(&repo, UntrackedFiles::Files, &evidence)?;
        let oracle = Command::new("git")
            .arg("-C")
            .arg(root)
            .args([
                "status",
                "--porcelain=v1",
                "--find-renames",
                "--untracked-files=all",
                "-z",
            ])
            .output()?;
        assert!(oracle.status.success());
        assert_eq!(
            actual,
            parse_working_tree_status(&oracle.stdout, &evidence)?
        );
        assert_eq!(actual.len(), 3);
        assert_eq!(
            actual[0]
                .previous_path
                .as_ref()
                .and_then(|p| p.utf8.as_deref()),
            Some("before")
        );
        assert!(!actual[0].review_evidence_only);
        let bounded = working_tree_status_interruptible(
            &repo,
            UntrackedFiles::Files,
            &[],
            &Arc::default(),
            1,
            1000,
            false,
        );
        drop(bounded.unwrap_err());
        Ok(())
    }
}
