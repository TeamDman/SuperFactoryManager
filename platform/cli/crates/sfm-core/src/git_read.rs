//! Read repository objects and working tree state with gix.
#[path = "git_read_status.rs"]
mod status;
pub use crate::ambient_git_path_witness::AmbientGitPathWitness;
pub use crate::ambient_git_path_witness::path_witness;
pub use crate::git_domain_error::GitDomainError;
pub use crate::git_path::GitPath;
pub use crate::working_tree_change::WorkingTreeChange;
use gix::progress::Discard;
use gix::status::UntrackedFiles;
pub use status::parse_working_tree_status;
pub use status::working_tree_status;
pub use status::working_tree_status_interruptible;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::str::from_utf8;

///
/// # Errors
/// Returns an error if the repository cannot be opened.
pub fn head_revision(path: &Path) -> eyre::Result<String> {
    Ok(gix::discover(path)?.head_id()?.to_string())
}

///
/// # Errors
/// Returns an error if no repository can be discovered from the path.
pub fn working_tree_dirty(
    repository: &gix::Repository,
    untracked: Option<UntrackedFiles>,
) -> eyre::Result<bool> {
    validate_index_length(repository)?;
    let mut status = repository.status(Discard)?;
    if let Some(untracked) = untracked {
        status = status.untracked_files(untracked);
    }
    Ok(status.into_iter([])?.next().transpose()?.is_some())
}

/// Checks for a merge in progress.
///
/// # Errors
/// Returns an error if the merge marker cannot be inspected.
#[cfg(test)]
pub fn is_merging(repository: &gix::Repository) -> eyre::Result<bool> {
    Ok(repository.git_dir().join("MERGE_HEAD").try_exists()?)
}

fn validate_index_length(repository: &gix::Repository) -> eyre::Result<()> {
    // The pinned gix-index version subtracts the checksum length before
    // validating a truncated file. Reject that corrupt input before decoding.
    match fs::metadata(repository.index_path()) {
        Ok(metadata) => eyre::ensure!(
            metadata.len() >= (12 + repository.object_hash().len_in_bytes()) as u64,
            "Git index is truncated"
        ),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

///
/// # Errors
/// Returns an error if Git cannot resolve the requested revision.
pub fn tag_names(path: &Path) -> eyre::Result<Vec<String>> {
    let repository = gix::discover(path)?;
    let mut names = Vec::new();
    for reference in repository.references()?.tags()? {
        let reference = reference.map_err(|error| eyre::eyre!("reading Git tag: {error}"))?;
        let name = from_utf8(reference.name().as_bstr())?;
        if let Some(name) = name.strip_prefix("refs/tags/") {
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_fixture;
    use crate::worktree::get_worktrees;
    use gix::index::entry::Stat;
    use gix::index::write::Options as IndexWriteOptions;
    use std::env;
    use std::io::Write;
    use std::process::Command;
    use std::process::Stdio;

    // Native Git constructs the reference fixtures and acts as the independent
    // oracle. Production metadata reads must not use this subprocess helper.
    fn git(root: &Path, args: &[&str], input: Option<&str>) -> String {
        let mut command = Command::new("git");
        for (key, _) in env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        let mut child = command
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = input {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn committed_repository(root: &Path) {
        git(root, &["init", "-b", "main"], None);
        git_fixture::commit(root, "fixture");
    }

    #[test]
    fn metadata_reads_cover_packed_tags_and_detached_heads() {
        let temp = tempfile::tempdir().unwrap();
        committed_repository(temp.path());
        let expected = git(temp.path(), &["rev-parse", "HEAD"], None);
        git(temp.path(), &["tag", "4.34.0-1.19.2"], None);
        git(
            temp.path(),
            &["tag", "-a", "4.34.0-1.21.1", "-m", "annotated"],
            None,
        );
        git(temp.path(), &["pack-refs", "--all"], None);
        assert_eq!(
            tag_names(temp.path()).unwrap(),
            ["4.34.0-1.19.2", "4.34.0-1.21.1"]
        );
        let nested = temp.path().join("nested");
        fs::create_dir(&nested).unwrap();
        assert_eq!(head_revision(&nested).unwrap(), expected);
        git(temp.path(), &["checkout", "--detach"], None);
        assert_eq!(head_revision(temp.path()).unwrap(), expected);
        assert!(!is_merging(&gix::open(temp.path()).unwrap()).unwrap());
    }

    #[test]
    fn dirty_status_includes_untracked_files_and_respects_excludes() -> eyre::Result<()> {
        let fixture = tempfile::tempdir()?;
        let repo = gix::init(fixture.path())?;
        let info = repo.git_dir().join("info");
        fs::create_dir_all(&info)?;
        fs::write(info.join("exclude"), "ignored.java\n")?;
        fs::write(fixture.path().join("ignored.java"), "ignored")?;
        assert!(!working_tree_dirty(&repo, None)?);
        fs::write(fixture.path().join("new.java"), "tracked later")?;
        assert!(working_tree_dirty(&repo, Some(UntrackedFiles::Files))?);
        assert!(!working_tree_dirty(&repo, Some(UntrackedFiles::None))?);
        Ok(())
    }

    #[test]
    fn status_reports_one_unmerged_path_and_rejects_a_truncated_index() -> eyre::Result<()> {
        use gix::bstr::ByteSlice;
        use gix::index::entry::Flags;
        use gix::index::entry::Mode;
        use gix::index::entry::Stage;
        let temp = tempfile::tempdir()?;
        let repo = gix::init(temp.path())?;
        let blob = repo.write_blob(b"data")?.detach();
        let mut index = repo.index_from_tree(&repo.empty_tree().id)?;
        let name = "space and café.java";
        for stage in [Stage::Base, Stage::Ours, Stage::Theirs] {
            index.dangerously_push_entry(
                Stat::default(),
                blob,
                Flags::from_stage(stage),
                Mode::FILE,
                name.as_bytes().as_bstr(),
            );
        }
        index.sort_entries();
        index.write(IndexWriteOptions::default())?;
        let changes = working_tree_status(&repo, UntrackedFiles::None, &[])?;
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].path.utf8.as_deref(), Some(name));
        assert_eq!(
            (changes[0].index_status, changes[0].worktree_status),
            ('U', 'U')
        );
        fs::write(repo.index_path(), b"corrupt")?;
        drop(working_tree_status(&repo, UntrackedFiles::None, &[]).unwrap_err());
        drop(working_tree_dirty(&repo, None).unwrap_err());
        Ok(())
    }

    #[test]
    fn worktree_inventory_and_merge_state_are_worktree_local() {
        let temp = tempfile::tempdir().unwrap();
        let main = temp.path().join("main");
        fs::create_dir(&main).unwrap();
        committed_repository(&main);
        let linked = temp.path().join("linked space");
        git(
            &main,
            &["worktree", "add", "-b", "1.19.2", linked.to_str().unwrap()],
            None,
        );
        let expected = get_worktrees(&main).unwrap();
        assert_eq!(expected.len(), 2);
        assert_eq!(expected[0].branch, "main");
        assert_eq!(expected[1].branch, "1.19.2");
        let observed = get_worktrees(&linked).unwrap();
        assert_eq!(
            observed.iter().map(|wt| &wt.branch).collect::<Vec<_>>(),
            expected.iter().map(|wt| &wt.branch).collect::<Vec<_>>()
        );
        let repo = gix::open(&linked).unwrap();
        fs::write(
            repo.git_dir().join("MERGE_HEAD"),
            head_revision(&main).unwrap(),
        )
        .unwrap();
        assert!(is_merging(&repo).unwrap());
        assert!(!is_merging(&gix::open(&main).unwrap()).unwrap());
        fs::remove_file(repo.git_dir().join("MERGE_HEAD")).unwrap();
        git(&linked, &["checkout", "--detach"], None);
        assert_eq!(get_worktrees(&main).unwrap().len(), 1);
    }

    #[test]
    fn unborn_repository_has_no_revision_or_conflicts() {
        let temp = tempfile::tempdir().unwrap();
        gix::init(temp.path()).unwrap();
        drop(head_revision(temp.path()).unwrap_err());
        let repo = gix::open(temp.path()).unwrap();
        assert_eq!(
            working_tree_status(&repo, UntrackedFiles::None, &[]).unwrap(),
            []
        );
        assert_eq!(tag_names(temp.path()).unwrap().len(), 0);
    }
}
