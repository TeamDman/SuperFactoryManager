use std::collections::BTreeSet;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::Read as _;
use std::path::Path;
use std::path::PathBuf;
use zip::ZipArchive;

pub(super) const MAX_EXTRACTED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
pub(super) const MAX_ZIP_ENTRIES: usize = 100_000;

pub(super) fn extract_zip_safely(
    zip: &mut ZipArchive<File>,
    destination: &Path,
) -> eyre::Result<()> {
    if zip.len() > MAX_ZIP_ENTRIES {
        eyre::bail!("JBRSDK ZIP has too many entries");
    }
    let mut seen = BTreeSet::new();
    let mut extracted_bytes = 0_u64;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let (relative, key) = safe_zip_name(entry.name())?;
        if entry.enclosed_name().is_none() || !seen.insert(key) {
            eyre::bail!(
                "JBRSDK ZIP has an unsafe or duplicate path: {}",
                entry.name()
            );
        }
        if entry.is_symlink()
            || entry.unix_mode().is_some_and(|mode| {
                let kind = mode & 0o170_000;
                kind != 0 && kind != if entry.is_dir() { 0o040_000 } else { 0o100_000 }
            })
        {
            eyre::bail!("JBRSDK ZIP contains a non-file entry: {}", entry.name());
        }
        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&output)?;
            continue;
        }
        let remaining = MAX_EXTRACTED_BYTES.saturating_sub(extracted_bytes);
        if entry.size() > remaining {
            eyre::bail!("JBRSDK ZIP exceeds the 8 GiB extraction limit");
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)?;
        let copied = io::copy(&mut (&mut entry).take(remaining + 1), &mut file)?;
        if copied != entry.size() {
            eyre::bail!("JBRSDK ZIP entry has an invalid size: {}", entry.name());
        }
        extracted_bytes += copied;
        file.sync_all()?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let permissions = mode & 0o777;
            if permissions != 0 {
                fs::set_permissions(&output, fs::Permissions::from_mode(permissions))?;
            }
        }
    }
    Ok(())
}

pub(super) fn safe_zip_name(name: &str) -> eyre::Result<(PathBuf, String)> {
    let name = name.strip_suffix('/').unwrap_or(name);
    if name.is_empty() || name.len() > 4096 || name.contains('\\') {
        eyre::bail!("Unsafe JBRSDK ZIP path: {name}");
    }
    let mut path = PathBuf::new();
    let mut normalized = Vec::new();
    for component in name.split('/') {
        let stem = component.split('.').next().unwrap_or_default();
        let upper = stem.to_ascii_uppercase();
        let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (upper.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.as_bytes()[3].is_ascii_digit()
                && upper.as_bytes()[3] != b'0');
        if component.is_empty()
            || component == "."
            || component == ".."
            || component.ends_with([' ', '.'])
            || component
                .chars()
                .any(|ch| ch <= '\u{1f}' || "<>:\"|?*".contains(ch))
            || reserved
        {
            eyre::bail!("Unsafe JBRSDK ZIP path: {name}");
        }
        path.push(component);
        normalized.push(component.to_lowercase());
    }
    Ok((path, normalized.join("/")))
}
