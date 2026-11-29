//! In-process Git worktrees and objects for filesystem fixtures.

use gix::Id;
use gix::ObjectId;
use gix::Repository;
use gix::actor::SignatureRef;
use gix::bstr::ByteSlice;
use gix::index::entry::Mode;
use gix::index::write::Options as IndexWriteOptions;
use gix::object::tree::Editor;
use gix::objs::tree::EntryKind;
use gix::open::Options as OpenOptions;
use gix::refs::transaction::PreviousValue;
use gix::worktree::stack::state::ignore::Source;
use std::fs;
use std::path::Path;

///
/// # Panics
/// Panics if the fixture repository cannot be initialized.
pub fn init(root: &Path) {
    gix::init(root).expect("initialize fixture repository");
}

/// # Panics
/// Panics if the fixture repository cannot be opened.
#[must_use]
pub fn open(root: &Path) -> Repository {
    gix::open_opts(
        root,
        OpenOptions::isolated().config_overrides([
            "user.name=SFM Fixture",
            "user.email=fixture@example.invalid",
        ]),
    )
    .expect("open fixture repository")
}

fn index_tree(repo: &Repository) -> Editor<'_> {
    let mut editor = repo.edit_tree(repo.empty_tree().id()).unwrap();
    let index = repo.index_or_empty().unwrap();
    for entry in index.entries() {
        let mode = entry.mode.to_tree_entry_mode().expect("fixture file mode");
        editor
            .upsert(entry.path(&index), mode.kind(), entry.id)
            .unwrap();
    }
    editor
}

fn write_index(repo: &Repository, tree: ObjectId) {
    repo.index_from_tree(&tree)
        .unwrap()
        .write(IndexWriteOptions::default())
        .unwrap();
}

/// Replace the selected index subtree with the fixture's literal worktree bytes.
pub fn stage(root: &Path, path: impl AsRef<Path>) {
    stage_path(root, path.as_ref(), false);
}

pub fn stage_forced(root: &Path, path: &Path) {
    stage_path(root, path, true);
}

fn stage_path(root: &Path, path: &Path, force: bool) {
    let root = dunce::simplified(root);
    let repo = open(root);
    let path = dunce::simplified(path);
    let selected = if path.is_absolute() {
        path.strip_prefix(root).unwrap()
    } else {
        path
    };
    let all = selected == Path::new(".") || selected.as_os_str().is_empty();
    let index = repo.index_or_empty().unwrap();
    let mut editor = repo.edit_tree(repo.empty_tree().id()).unwrap();
    for entry in index.entries() {
        let name = entry.path(&index);
        if !all && !Path::new(name.to_str().unwrap()).starts_with(selected) {
            editor
                .upsert(
                    name,
                    entry.mode.to_tree_entry_mode().unwrap().kind(),
                    entry.id,
                )
                .unwrap();
        }
    }
    let mut excludes = repo
        .excludes(&index, None, Source::WorktreeThenIdMappingIfNotSkipped)
        .unwrap();
    let trust_filemode = cfg!(unix)
        && repo
            .config_snapshot()
            .boolean("core.filemode")
            .unwrap_or(true);
    let selected = if all {
        root.to_owned()
    } else {
        root.join(selected)
    };
    if selected.symlink_metadata().is_ok() {
        for item in walkdir::WalkDir::new(selected)
            .into_iter()
            .filter_entry(|entry| entry.file_name() != ".git")
        {
            let item = item.unwrap();
            if item.file_type().is_dir() {
                continue;
            }
            let name = item
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            let tracked = index.entry_by_path(name.as_bytes().as_bstr());
            if tracked.is_none() && !force && excludes.at_path(&name, None).unwrap().is_excluded() {
                continue;
            }
            let (kind, bytes) = if item.file_type().is_symlink() {
                (
                    EntryKind::Link,
                    fs::read_link(item.path())
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .as_bytes()
                        .to_vec(),
                )
            } else {
                let executable = !trust_filemode
                    && tracked.is_some_and(|entry| entry.mode == Mode::FILE_EXECUTABLE);
                let kind = if executable {
                    EntryKind::BlobExecutable
                } else if trust_filemode {
                    file_kind(item.path())
                } else {
                    EntryKind::Blob
                };
                (kind, fs::read(item.path()).unwrap())
            };
            let oid = repo.write_blob(bytes).unwrap();
            editor.upsert(name.as_str(), kind, oid).unwrap();
        }
    }
    let tree = editor.write().unwrap().detach();
    write_index(&repo, tree);
}

fn file_kind(path: &Path) -> EntryKind {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(path).unwrap().permissions().mode() & 0o111 != 0 {
            return EntryKind::BlobExecutable;
        }
    }
    let _ = path;
    EntryKind::Blob
}

///
/// # Panics
/// Panics if the fixture index cannot be committed.
#[expect(
    clippy::must_use_candidate,
    reason = "Fixture callers can use the commit side effect without the object ID."
)]
pub fn commit(root: &Path, message: &str) -> String {
    commit_with_parent(root, message, None)
}

/// Record a fixture merge using the staged tree and an additional parent.
///
/// # Panics
/// Panics if the parent cannot be resolved or the fixture index cannot be committed.
pub fn merge_commit(root: &Path, message: &str, merged_ref: &str) {
    let parent = open(root).rev_parse_single(merged_ref).unwrap().detach();
    commit_with_parent(root, message, Some(parent));
}

fn commit_with_parent(root: &Path, message: &str, additional_parent: Option<ObjectId>) -> String {
    let repo = open(root);
    let tree = index_tree(&repo).write().unwrap().detach();
    let parent = repo.head_id().ok().map(Id::detach);
    repo.commit_as(
        signature(),
        signature(),
        "HEAD",
        message,
        tree,
        parent.into_iter().chain(additional_parent),
    )
    .unwrap()
    .to_string()
}

fn signature() -> SignatureRef<'static> {
    SignatureRef {
        name: b"SFM Fixture".as_bstr(),
        email: b"fixture@example.invalid".as_bstr(),
        time: "1234567890 +0000",
    }
}

///
/// # Panics
/// Panics if the fixture has no readable HEAD.
#[must_use]
pub fn head(root: &Path) -> String {
    open(root).head_id().unwrap().to_string()
}

///
/// # Panics
/// Panics if the named fixture reference cannot be written.
pub fn point_ref(root: &Path, name: &str, oid: &str) {
    open(root)
        .reference(
            name,
            ObjectId::from_hex(oid.as_bytes()).unwrap(),
            PreviousValue::Any,
            "fixture reference",
        )
        .unwrap();
}

///
/// # Panics
/// Panics if the fixture commit or tree entry is missing.
#[must_use]
pub fn object_at(root: &Path, commit: &str, path: &str) -> ObjectId {
    let repo = open(root);
    let tree = repo
        .find_commit(ObjectId::from_hex(commit.as_bytes()).unwrap())
        .unwrap()
        .tree()
        .unwrap();
    tree.lookup_entry_by_path(path)
        .unwrap()
        .unwrap()
        .id()
        .detach()
}
