use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::checked_path::validate_relative_path;
use sha2::Digest as _;
use std::fs;
use std::io;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
/// Store only authored/allowlisted bytes; no links to mutable personal caches.
fn directory(stage: &Path) -> eyre::Result<PathBuf> {
    let parent = checked_directory(
        stage
            .parent()
            .ok_or_else(|| eyre::eyre!("staging parent missing"))?,
    )?;
    let root = parent.join(".sfm-container-blobs");
    fs::create_dir_all(&root)?;
    checked_directory(&root)
}
fn copy_verified(mut input: impl Read, mut output: impl Write, digest: &str) -> eyre::Result<()> {
    let mut hash = sha2::Sha256::new();
    let mut buffer = vec![0_u8; 65536].into_boxed_slice();
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
        hash.update(&buffer[..count]);
    }
    eyre::ensure!(
        format!("sha256:{:x}", hash.finalize()) == digest,
        "container blob content does not match {digest}"
    );
    Ok(())
}

fn verify(root: &Path, name: &str, digest: &str) -> eyre::Result<PathBuf> {
    let path = checked_file(root, name)?;
    copy_verified(fs::File::open(&path)?, io::sink(), digest)?;
    Ok(path)
}
fn publish(
    stage: &Path,
    relative: &str,
    digest: &str,
    write: impl FnOnce(&mut fs::File) -> eyre::Result<()>,
) -> eyre::Result<()> {
    validate_relative_path(relative)?;
    let root = directory(stage)?;
    let name = digest
        .strip_prefix("sha256:")
        .ok_or_else(|| eyre::eyre!("invalid content-store digest"))?;
    eyre::ensure!(
        name.len() == 64
            && name
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "invalid content-store digest"
    );
    let object = root.join(name);
    let source = if object.try_exists()? {
        verify(&root, name, digest)?
    } else {
        let mut temporary = tempfile::NamedTempFile::new_in(&root)?;
        write(temporary.as_file_mut())?;
        temporary.as_file_mut().sync_all()?;
        match temporary.persist_noclobber(&object) {
            Ok(_published) => checked_file(&root, name)?,
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                verify(&root, name, digest)?
            }
            Err(error) => return Err(error.error.into()),
        }
    };
    let destination = stage.join(relative);
    fs::create_dir_all(
        destination
            .parent()
            .ok_or_else(|| eyre::eyre!("content destination parent missing"))?,
    )?;
    eyre::ensure!(!destination.exists(), "content output already exists");
    if fs::hard_link(&source, &destination).is_err() {
        fs::copy(source, destination)?;
    }
    Ok(())
}
/// The caller calculated `digest` from this immutable slice.
pub(super) fn bytes_with_digest(
    stage: &Path,
    relative: &str,
    bytes: &[u8],
    digest: &str,
) -> eyre::Result<()> {
    publish(stage, relative, digest, |out| {
        out.write_all(bytes)?;
        Ok(())
    })
}
pub(super) fn file(
    stage: &Path,
    relative: &str,
    digest: &str,
    input: &mut fs::File,
) -> eyre::Result<()> {
    use std::io::Seek as _;
    publish(stage, relative, digest, |out| {
        input.rewind()?;
        copy_verified(input, out, digest)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_projection::provenance::sha256;

    #[test]
    fn changed_input_during_export_never_publishes_under_the_original_digest() -> eyre::Result<()> {
        let tmp = tempfile::tempdir()?;
        let stage = tmp.path().join("stage");
        fs::create_dir(&stage)?;
        let path = tmp.path().join("input");
        fs::write(&path, b"changed!")?;
        let mut input = fs::File::open(&path)?;
        let digest = sha256(b"original");
        assert!(file(&stage, "artifact", &digest, &mut input).is_err());
        assert!(!stage.join("artifact").exists());
        assert!(!directory(&stage)?.join(&digest[7..]).exists());

        fs::write(&path, b"original")?;
        file(&stage, "artifact", &digest, &mut input)?;
        assert_eq!(fs::read(stage.join("artifact"))?, b"original");
        Ok(())
    }
}
