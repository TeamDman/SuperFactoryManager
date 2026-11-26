//! In-process Git worktrees and objects for filesystem fixtures.

use gix::ObjectId;
use gix::bstr::ByteSlice;
use gix::objs::tree::EntryKind;
use gix::refs::transaction::PreviousValue;
use std::path::Path;

pub fn init(root: &Path) {
    gix::init(root).expect("initialize fixture repository");
}

fn open(root: &Path) -> gix::Repository {
    gix::open_opts(
        root,
        gix::open::Options::isolated().config_overrides([
            "user.name=SFM Fixture",
            "user.email=fixture@example.invalid",
        ]),
    )
    .expect("open fixture repository")
}

fn index_tree(repo: &gix::Repository) -> gix::object::tree::Editor<'_> {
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

fn write_index(repo: &gix::Repository, tree: ObjectId) {
    repo.index_from_tree(&tree)
        .unwrap()
        .write(Default::default())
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
        .excludes(
            &index,
            None,
            gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
        )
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
                    std::fs::read_link(item.path())
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .as_bytes()
                        .to_vec(),
                )
            } else {
                let executable = !trust_filemode
                    && tracked.is_some_and(|entry| {
                        entry.mode == gix::index::entry::Mode::FILE_EXECUTABLE
                    });
                let kind = if executable {
                    EntryKind::BlobExecutable
                } else if trust_filemode {
                    file_kind(item.path())
                } else {
                    EntryKind::Blob
                };
                (kind, std::fs::read(item.path()).unwrap())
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
        if std::fs::metadata(path).unwrap().permissions().mode() & 0o111 != 0 {
            return EntryKind::BlobExecutable;
        }
    }
    let _ = path;
    EntryKind::Blob
}

pub fn stage_object(root: &Path, path: &str, kind: EntryKind, oid: ObjectId) {
    let repo = open(root);
    let mut editor = index_tree(&repo);
    editor.upsert(path, kind, oid).unwrap();
    let tree = editor.write().unwrap().detach();
    write_index(&repo, tree);
}

pub fn commit(root: &Path, message: &str) -> String {
    let repo = open(root);
    let tree = index_tree(&repo).write().unwrap().detach();
    let parent = repo.head_id().ok().map(gix::Id::detach);
    repo.commit_as(signature(), signature(), "HEAD", message, tree, parent)
        .unwrap()
        .to_string()
}

fn signature() -> gix::actor::SignatureRef<'static> {
    gix::actor::SignatureRef {
        name: b"SFM Fixture".as_bstr(),
        email: b"fixture@example.invalid".as_bstr(),
        time: "1234567890 +0000",
    }
}

pub fn head(root: &Path) -> String {
    open(root).head_id().unwrap().to_string()
}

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

pub fn annotated_tag(root: &Path, name: &str, target: &str, message: &str) {
    open(root)
        .tag(
            name,
            ObjectId::from_hex(target.as_bytes()).unwrap(),
            gix::objs::Kind::Commit,
            Some(signature()),
            message,
            PreviousValue::MustNotExist,
        )
        .unwrap();
}

pub fn reference(root: &Path, name: &str) -> String {
    open(root).find_reference(name).unwrap().id().to_string()
}

pub fn clean(root: &Path) -> bool {
    let repo = open(root);
    repo.status(gix::progress::Discard)
        .unwrap()
        .into_iter([])
        .unwrap()
        .next()
        .transpose()
        .unwrap()
        .is_none()
}

pub fn set_index_flag(root: &Path, path: &str, flag: gix::index::entry::Flags, enabled: bool) {
    let mut index = open(root).open_index().unwrap();
    let entry = index
        .entry_mut_by_path_and_stage(
            path.as_bytes().as_bstr(),
            gix::index::entry::Stage::Unconflicted,
        )
        .unwrap();
    use gix::index::entry::Flags;
    entry.flags.set(flag, enabled);
    let extended = entry
        .flags
        .intersects(Flags::SKIP_WORKTREE | Flags::INTENT_TO_ADD);
    entry.flags.set(Flags::EXTENDED, extended);
    index.write(Default::default()).unwrap();
}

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
