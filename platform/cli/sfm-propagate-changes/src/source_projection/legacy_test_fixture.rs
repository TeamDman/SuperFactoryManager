//! Test-only historical witnesses for the retired snapshot workflow.
//! Production generation never reads this checkpoint.

use eyre::Result;
use eyre::ensure;
use gix::bstr::ByteSlice;
use std::path::Path;

pub(crate) const CHECKPOINT: &str = "556e4f0994b88873189eff18e4eef4ebcd629279";

pub(crate) fn read(root: &Path, path: &str) -> Result<Vec<u8>> {
    let repository = gix::open(root)?;
    let commit = repository.find_commit(gix::ObjectId::from_hex(CHECKPOINT.as_bytes())?)?;
    let entry = commit
        .tree()?
        .lookup_entry_by_path(path)?
        .ok_or_else(|| eyre::eyre!("historical fixture is unavailable: {path}"))?;
    Ok(repository.find_blob(entry.object_id())?.data.clone())
}

pub(crate) fn materialize(destination: &Path, paths: &[&str]) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let repository = gix::open_opts(root, gix::open::Options::isolated())?;
    let tree = repository
        .find_commit(gix::ObjectId::from_hex(CHECKPOINT.as_bytes())?)?
        .tree()?;
    for relative in paths {
        let entry = tree
            .lookup_entry_by_path(relative)?
            .ok_or_else(|| eyre::eyre!("historical fixture is unavailable: {relative}"))?;
        write_entry(
            &repository,
            &destination.join(relative),
            entry.mode().kind(),
            entry.object_id(),
        )?;
    }
    Ok(())
}

fn write_entry(
    repository: &gix::Repository,
    path: &Path,
    kind: gix::objs::tree::EntryKind,
    oid: gix::ObjectId,
) -> Result<()> {
    use gix::objs::tree::EntryKind;
    match kind {
        EntryKind::Tree => {
            std::fs::create_dir_all(path)?;
            for item in repository.find_tree(oid)?.iter() {
                let item = item?;
                let name = item.filename().to_str()?;
                ensure!(
                    Path::new(name).file_name().and_then(|part| part.to_str()) == Some(name)
                        && !name.contains(['/', '\\'])
                        && !name.eq_ignore_ascii_case(".git"),
                    "unsafe fixture tree entry: {name}"
                );
                write_entry(
                    repository,
                    &path.join(name),
                    item.mode().kind(),
                    item.object_id(),
                )?;
            }
        }
        EntryKind::Blob | EntryKind::BlobExecutable => {
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, &repository.find_blob(oid)?.data)?;
            #[cfg(unix)]
            if kind == EntryKind::BlobExecutable {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        _ => eyre::bail!("unsupported historical fixture entry at {}", path.display()),
    }
    Ok(())
}
