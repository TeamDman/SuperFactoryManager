use crate::release_review_git::GitPath;
use crate::release_review_git::WorkingTreeChange;
use crate::release_review_git::path_witness;
use gix::diff::index::ChangeRef;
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

pub(crate) fn working_tree_status(
    repo: &gix::Repository,
    untracked: UntrackedFiles,
    evidence_paths: &[String],
) -> eyre::Result<Vec<WorkingTreeChange>> {
    collect_status(
        repo,
        untracked,
        &[],
        evidence_paths,
        Arc::default(),
        (100_000, usize::MAX),
        false,
    )
}

pub(crate) fn working_tree_status_interruptible(
    repo: &gix::Repository,
    untracked: UntrackedFiles,
    literal_paths: &[String],
    interrupt: Arc<AtomicBool>,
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

fn collect_status(
    repo: &gix::Repository,
    untracked: UntrackedFiles,
    literal_paths: &[String],
    evidence_paths: &[String],
    interrupt: Arc<AtomicBool>,
    limits: (usize, usize),
    ignore_submodules: bool,
) -> eyre::Result<Vec<WorkingTreeChange>> {
    let evidence: BTreeSet<&[u8]> = evidence_paths.iter().map(String::as_bytes).collect();
    let patterns = literal_paths
        .iter()
        .map(|p| format!(":(top,literal){p}").into());
    let mut records = BTreeMap::<(Vec<u8>, bool), StatusColumns>::new();
    let mut bytes = 0usize;
    super::validate_index_length(repo)?;
    let mut platform = repo.status(gix::progress::Discard)?;
    if ignore_submodules {
        platform = platform.index_worktree_submodules(None);
    }
    // Stream both status passes so the caller can stop at its row or byte limit.
    let iter = platform
        .index_worktree_options_mut(|options| options.thread_limit = Some(1))
        .untracked_files(untracked)
        .tree_index_track_renames(TrackRenames::Given(Default::default()))
        .index_worktree_rewrites(None)
        .should_interrupt_owned(Arc::clone(&interrupt))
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
        match item {
            Item::TreeIndex(change) => {
                let columns = records.entry((path, false)).or_default();
                if columns.preserve_index_status {
                    continue;
                }
                columns.index = match change {
                    ChangeRef::Addition { .. } => 'A',
                    ChangeRef::Deletion { .. } => 'D',
                    ChangeRef::Modification {
                        previous_entry_mode,
                        entry_mode,
                        ..
                    } => {
                        if (previous_entry_mode.bits() ^ entry_mode.bits()) & 0o170000 == 0 {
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
                    continue;
                };
                if let WorktreeItem::DirectoryContents { entry, .. } = &change {
                    if entry.status != gix::dir::entry::Status::Untracked {
                        continue;
                    }
                    let mut path = path;
                    if entry.disk_kind == Some(gix::dir::entry::Kind::Directory) {
                        path.push(b'/');
                    }
                    records.insert(
                        (path, true),
                        StatusColumns {
                            index: '?',
                            worktree: '?',
                            ..Default::default()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_fixture;
    use crate::release_review_git::parse_working_tree_status;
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
            Arc::default(),
            1,
            1000,
            false,
        );
        assert!(bounded.is_err());
        Ok(())
    }
}
