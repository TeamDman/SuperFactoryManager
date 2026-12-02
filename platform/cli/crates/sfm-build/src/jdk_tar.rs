use super::MAX_ARCHIVE_BYTES;
use super::MAX_EXTRACTED_BYTES;
use super::MAX_ZIP_ENTRIES;
use super::RECEIPT_NAME;
use super::safe_zip_name;
use crate::file_identity::file_identity;
use crate::jdk_install_control::InstallControl;
use eyre::Result;
use eyre::ensure;
use flate2::read::MultiGzDecoder;
#[cfg(test)]
use flate2::write::GzEncoder;
use sha2::Digest;
use sha2::Sha512;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::{self};
use std::io;
use std::io::Read;
use std::io::Seek;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use std::time::Duration;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Operation {
    Extract,
    Verify,
}

#[derive(Debug)]
enum Member {
    Directory(Option<u32>),
    File,
    Symlink(String, PathBuf),
    Hardlink(PathBuf),
}

struct HashReader<'a> {
    file: &'a mut File,
    hash: &'a mut Sha512,
}
impl Read for HashReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        self.hash.update(&buf[..n]);
        Ok(n)
    }
}

fn safe_path(raw: &str) -> Result<PathBuf> {
    ensure!(
        raw.len() <= 4096 && !raw.contains('\\'),
        "Invalid SDK tar path"
    );
    Ok(safe_zip_name(raw.trim_end_matches('/'))?.0)
}

fn relative_target(link: &Path, target: &str) -> Result<PathBuf> {
    ensure!(
        !target.is_empty()
            && target.len() <= 4096
            && !target.starts_with('/')
            && !target.contains('\\'),
        "Invalid SDK symlink"
    );
    let mut path = link.parent().unwrap_or(Path::new("")).to_path_buf();
    for part in target.split('/') {
        match part {
            "." | "" => {}
            ".." => ensure!(path.pop(), "SDK symlink escapes the installation"),
            part => path.push(safe_path(part)?),
        }
    }
    ensure!(
        !path.as_os_str().is_empty(),
        "SDK symlink points at installation root"
    );
    Ok(path)
}

#[cfg_attr(
    not(unix),
    expect(
        clippy::unnecessary_wraps,
        reason = "Unix extraction sets or verifies permission bits at the same call sites."
    )
)]
fn mode(path: &Path, bits: u32, operation: Operation) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let bits = bits & 0o777;
        if operation == Operation::Extract {
            fs::set_permissions(path, fs::Permissions::from_mode(bits))?;
        } else {
            ensure!(
                fs::symlink_metadata(path)?.permissions().mode() & 0o777 == bits,
                "SDK permissions changed: {}",
                path.display()
            );
        }
    }
    #[cfg(not(unix))]
    let _ = (path, bits, operation);
    Ok(())
}

#[cfg(test)]
pub(super) fn fixture(link: bool) -> Vec<u8> {
    let encoder = GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    for (path, bytes, mode) in [
        ("sdk/bin/java", b"java".as_slice(), 0o755),
        ("sdk/bin/javac", b"javac", 0o755),
        ("sdk/lib/modules", b"modules", 0o644),
        ("sdk/lib/LICENSE", b"license", 0o644),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(mode);
        builder.append_data(&mut header, path, bytes).unwrap();
    }
    if link {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_mode(0o777);
        header.set_size(0);
        builder
            .append_link(&mut header, "sdk/legal/LICENSE", "../lib/LICENSE")
            .unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_tar_extracts_and_checks_the_pinned_stream() -> Result<()> {
        let bytes = fixture(cfg!(unix));
        let sha = format!("{:x}", Sha512::digest(&bytes));
        let home = tempfile::tempdir()?;
        let mut file = tempfile::tempfile()?;
        file.write_all(&bytes)?;
        process(
            &mut file,
            Operation::Extract,
            home.path(),
            &sha,
            InstallControl::default(),
        )?;
        process(
            &mut file,
            Operation::Verify,
            home.path(),
            &sha,
            InstallControl::default(),
        )?;
        fs::write(home.path().join("bin/java"), b"evil")?;
        assert!(
            process(
                &mut file,
                Operation::Verify,
                home.path(),
                &sha,
                InstallControl::default()
            )
            .is_err()
        );
        Ok(())
    }
}

fn directory(path: &Path, operation: Operation) -> Result<()> {
    if operation == Operation::Extract {
        match fs::create_dir(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(
        fs::symlink_metadata(path)?.file_type().is_dir(),
        "SDK directory changed: {}",
        path.display()
    );
    Ok(())
}

fn verify_inventory(
    members: &BTreeMap<PathBuf, Member>,
    home: &Path,
    op: Operation,
    control: InstallControl<'_>,
) -> Result<()> {
    for required in ["bin/java", "bin/javac", "lib/modules"] {
        ensure!(
            matches!(members.get(Path::new(required)), Some(Member::File)),
            "Missing SDK file {required}"
        );
    }
    for (rel, member) in members {
        let path = home.join(rel);
        match member {
            Member::Symlink(target, resolved) => {
                ensure!(
                    matches!(
                        members.get(resolved),
                        Some(Member::File | Member::Directory(_))
                    ),
                    "Invalid SDK symlink target"
                );
                if op == Operation::Extract {
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(target, &path)?;
                    #[cfg(not(unix))]
                    eyre::bail!("SDK symlink installation requires Unix");
                }
                ensure!(
                    fs::read_link(&path)?.as_os_str() == target.as_str(),
                    "SDK symlink changed"
                );
            }
            Member::Hardlink(target) => {
                ensure!(
                    matches!(members.get(target), Some(Member::File)),
                    "Invalid SDK hardlink target"
                );
                let target = home.join(target);
                if op == Operation::Extract {
                    fs::hard_link(&target, &path)?;
                } else {
                    ensure!(
                        fs::symlink_metadata(&path)?.is_file(),
                        "SDK hardlink changed"
                    );
                    ensure!(
                        file_identity(&File::open(&path)?)? == file_identity(&File::open(target)?)?,
                        "SDK hardlink inode changed"
                    );
                }
            }
            _ => {}
        }
    }
    if op == Operation::Verify {
        for item in walkdir::WalkDir::new(home).min_depth(1).follow_links(false) {
            control.checkpoint()?;
            let item = item?;
            let rel = item.path().strip_prefix(home)?;
            ensure!(
                rel == Path::new(RECEIPT_NAME) || members.contains_key(rel),
                "Unexpected extra SDK path: {}",
                rel.display()
            );
        }
    }
    for (rel, member) in members.iter().rev() {
        if let Member::Directory(Some(bits)) = member {
            mode(&home.join(rel), *bits, op)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct TarExtensions {
    path: Option<String>,
    link_target: Option<String>,
    size_override: Option<u64>,
}

impl TarExtensions {
    fn read(&mut self, entry: &mut impl Read, kind: tar::EntryType, size: u64) -> Result<()> {
        let Self {
            path,
            link_target,
            size_override,
        } = self;
        ensure!(
            size <= 64 * 1024,
            "SDK tar extended header exceeds its limit"
        );
        let mut payload = Vec::new();
        entry.read_to_end(&mut payload)?;
        if kind.is_gnu_longname() || kind.is_gnu_longlink() {
            let name = from_utf8(payload.strip_suffix(&[0]).unwrap_or(&payload))?.to_owned();
            let slot = if kind.is_gnu_longname() {
                path
            } else {
                link_target
            };
            ensure!(slot.replace(name).is_none(), "Duplicate GNU path extension");
        } else {
            for kv in tar::PaxExtensions::new(&payload) {
                let kv = kv?;
                match kv.key()? {
                    "path" | "linkpath" | "size" if kind.is_pax_global_extensions() => {
                        eyre::bail!("Unexpected global SDK path or size override");
                    }
                    "path" => *path = Some(kv.value()?.to_owned()),
                    "linkpath" => *link_target = Some(kv.value()?.to_owned()),
                    "size" => *size_override = Some(kv.value()?.parse::<u64>()?),
                    k if k.starts_with("GNU.sparse") => {
                        eyre::bail!("Sparse SDK tar entries are unsupported");
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

struct TarFileTransfer<'a> {
    op: Operation,
    control: InstallControl<'a>,
    started: Instant,
    data: Vec<u8>,
    comparison: Vec<u8>,
}

impl TarFileTransfer<'_> {
    fn file(
        &mut self,
        entry: &mut impl Read,
        output: &Path,
        rel: &Path,
        size: u64,
        bits: u32,
    ) -> Result<()> {
        let Self {
            op,
            control,
            started,
            data,
            comparison,
        } = self;
        let (op, control, started) = (*op, *control, *started);
        let mut disk = if op == Operation::Extract {
            File::create_new(output)?
        } else {
            let metadata = fs::symlink_metadata(output)?;
            ensure!(
                metadata.is_file() && metadata.len() == size,
                "SDK file type or size changed: {}",
                rel.display()
            );
            let mut opts = OpenOptions::new();
            opts.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                opts.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
            }
            let file = opts.open(output)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                let opened = file.metadata()?;
                ensure!(
                    (metadata.dev(), metadata.ino()) == (opened.dev(), opened.ino()),
                    "SDK file changed while opening"
                );
            }
            file
        };
        let mut count = 0;
        loop {
            control.checkpoint()?;
            ensure!(
                started.elapsed() < Duration::from_secs(3600),
                "SDK archive processing timed out"
            );
            let n = entry.read(data)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            if op == Operation::Extract {
                control.pace(n, started)?;
                disk.write_all(&data[..n])?;
            } else {
                disk.read_exact(&mut comparison[..n])?;
                ensure!(
                    comparison[..n] == data[..n],
                    "SDK file content changed: {}",
                    rel.display()
                );
            }
        }
        ensure!(count == size, "Truncated SDK entry");
        if op == Operation::Extract {
            disk.sync_all()?;
        } else {
            ensure!(
                disk.read(&mut comparison[..1])? == 0,
                "SDK file grew during audit"
            );
        }
        mode(output, bits, op)?;
        Ok(())
    }
}

fn check_member_ancestry(
    rel: &Path,
    is_dir: bool,
    home: &Path,
    op: Operation,
    folded: &mut BTreeMap<String, PathBuf>,
    members: &mut BTreeMap<PathBuf, Member>,
) -> Result<()> {
    let mut ancestors = rel
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .collect::<Vec<_>>();
    ancestors.reverse();
    for path in ancestors {
        let lower = path.to_string_lossy().to_lowercase();
        ensure!(
            folded.entry(lower).or_insert_with(|| path.to_owned()) == path,
            "Case-colliding SDK archive paths"
        );
        if path != rel || is_dir {
            ensure!(
                matches!(
                    members
                        .entry(path.into())
                        .or_insert(Member::Directory(None)),
                    Member::Directory(_)
                ),
                "SDK archive traverses a non-directory"
            );
            directory(&home.join(path), op)?;
        }
    }
    Ok(())
}

fn read_link_member(
    entry: &tar::Entry<'_, impl Read>,
    kind: tar::EntryType,
    link_override: Option<String>,
    rel: &Path,
    entry_root: &OsStr,
) -> Result<Member> {
    let target = match link_override {
        Some(link) => link,
        None => from_utf8(
            &entry
                .link_name_bytes()
                .ok_or_else(|| eyre::eyre!("Missing SDK link target"))?,
        )?
        .to_owned(),
    };
    if kind.is_symlink() {
        let resolved = relative_target(rel, &target)?;
        Ok(Member::Symlink(target, resolved))
    } else if kind.is_hard_link() {
        let target = safe_path(&target)?;
        Ok(Member::Hardlink(
            target.strip_prefix(Path::new(entry_root))?.to_owned(),
        ))
    } else {
        eyre::bail!("Unsupported SDK archive entry type");
    }
}

fn read_members(
    archive: &mut tar::Archive<impl Read>,
    home: &Path,
    transfer: &mut TarFileTransfer<'_>,
) -> Result<BTreeMap<PathBuf, Member>> {
    let (op, control, started) = (transfer.op, transfer.control, transfer.started);
    let mut members = BTreeMap::<PathBuf, Member>::new();
    let mut folded = BTreeMap::<String, PathBuf>::new();
    let mut explicit = BTreeSet::new();
    let mut root = None;
    let mut total = 0u64;
    let mut extensions = TarExtensions::default();

    for (index, item) in archive.entries()?.raw(true).enumerate() {
        control.checkpoint()?;
        ensure!(
            started.elapsed() < Duration::from_secs(3600),
            "SDK archive processing timed out"
        );
        ensure!(index < MAX_ZIP_ENTRIES, "SDK archive has too many entries");
        let mut entry = item?;
        let kind = entry.header().entry_type();
        let size = entry.size();
        if kind.is_gnu_longname()
            || kind.is_gnu_longlink()
            || kind.is_pax_local_extensions()
            || kind.is_pax_global_extensions()
        {
            extensions.read(&mut entry, kind, size)?;
            continue;
        }
        ensure!(
            extensions.size_override.take().is_none_or(|n| n == size),
            "SDK tar entry size differs from extended header"
        );
        let name = match extensions.path.take() {
            Some(name) => name,
            None => from_utf8(&entry.path_bytes())?.to_owned(),
        };
        let link_override = extensions.link_target.take();
        let full = safe_path(&name)?;
        let mut parts = full.iter();
        let entry_root = parts
            .next()
            .ok_or_else(|| eyre::eyre!("Empty SDK archive path"))?;
        ensure!(
            root.get_or_insert_with(|| entry_root.to_owned()) == entry_root,
            "SDK archive has multiple roots"
        );
        let rel = parts.collect::<PathBuf>();
        ensure!(kind.is_file() || size == 0, "SDK non-file entry has data");
        if rel.as_os_str().is_empty() {
            ensure!(kind.is_dir(), "SDK archive root is not a directory");
            continue;
        }
        ensure!(
            !rel.starts_with(RECEIPT_NAME) && explicit.insert(rel.clone()),
            "Reserved or duplicate SDK path"
        );
        check_member_ancestry(&rel, kind.is_dir(), home, op, &mut folded, &mut members)?;
        let output = home.join(&rel);
        let bits = entry.header().mode()?;
        let member = if kind.is_dir() {
            Member::Directory(Some(bits))
        } else {
            ensure!(
                !members.contains_key(&rel),
                "SDK archive replaces a directory"
            );
            if kind.is_file() {
                total = total
                    .checked_add(size)
                    .filter(|n| *n <= MAX_EXTRACTED_BYTES)
                    .ok_or_else(|| eyre::eyre!("SDK archive exceeds extraction limit"))?;
                if op == Operation::Extract
                    && let Some(rate) = control.extraction_bytes_per_second
                {
                    ensure!(
                        total <= 3600 * rate,
                        "Paced SDK extraction exceeds one hour"
                    );
                }
                transfer.file(&mut entry, &output, &rel, size, bits)?;
                Member::File
            } else {
                read_link_member(&entry, kind, link_override, &rel, entry_root)?
            }
        };
        members.insert(rel, member);
    }
    ensure!(
        extensions.path.is_none()
            && extensions.link_target.is_none()
            && extensions.size_override.is_none(),
        "Dangling SDK archive extension"
    );
    Ok(members)
}

/// Read from the same open archive that supplies the pinned digest. All writes go into the caller's
/// unpublished private staging directory. Links are created only after checking the complete inventory.
pub(super) fn process(
    file: &mut File,
    op: Operation,
    home: &Path,
    sha: &str,
    control: InstallControl<'_>,
) -> Result<()> {
    ensure!(
        fs::symlink_metadata(home)?.is_dir(),
        "SDK target must be a real directory"
    );
    if op == Operation::Extract {
        ensure!(
            fs::read_dir(home)?.next().is_none(),
            "SDK extraction target must be empty"
        );
    }
    ensure!(
        file.metadata()?.len() <= MAX_ARCHIVE_BYTES,
        "SDK archive exceeds download limit"
    );
    control.checkpoint()?;
    let started = Instant::now();
    file.rewind()?;
    let mut hash = Sha512::new();
    let stream = MultiGzDecoder::new(HashReader {
        file,
        hash: &mut hash,
    });
    let mut archive = tar::Archive::new(stream.take(MAX_EXTRACTED_BYTES + (1 << 30) + 1));
    let mut transfer = TarFileTransfer {
        op,
        control,
        started,
        data: vec![0; 64 * 1024],
        comparison: vec![0; 64 * 1024],
    };
    let members = read_members(&mut archive, home, &mut transfer)?;
    let mut tail = archive.into_inner();
    loop {
        control.checkpoint()?;
        let n = tail.read(&mut transfer.data)?;
        if n == 0 {
            break;
        }
        ensure!(
            transfer.data[..n].iter().all(|b| *b == 0),
            "SDK tar contains nonzero trailing content"
        );
    }
    ensure!(tail.limit() > 0, "Decompressed SDK exceeds stream limit");
    ensure!(
        format!("{:x}", hash.finalize()) == sha,
        "SDK archive SHA-512 mismatch"
    );
    verify_inventory(&members, home, op, control)?;
    Ok(())
}
