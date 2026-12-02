use crate::jar_build::engine::NormalizedJar;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::io::Read as _;
use std::path::Path;
use zip::ZipArchive;

pub(super) fn read_normalized_jar(
    path: &Path,
    strict_manifest: bool,
) -> eyre::Result<NormalizedJar> {
    if !path.is_file() {
        eyre::bail!("Jar does not exist: {}", path.display());
    }

    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to open jar {}", path.display()))?;
    let mut entries = BTreeMap::new();
    let mut manifest_sha1 = None;
    let mut total_entries = 0usize;

    for index in 0..archive.len() {
        let mut file = archive.by_index(index).wrap_err_with(|| {
            format!("Failed to read jar entry #{index} from {}", path.display())
        })?;
        let name = file.name().replace('\\', "/");
        if name.ends_with('/') {
            continue;
        }

        total_entries += 1;
        let mut entry_bytes = Vec::new();
        file.read_to_end(&mut entry_bytes)
            .wrap_err_with(|| format!("Failed to read jar entry {name} from {}", path.display()))?;

        if name.eq_ignore_ascii_case("META-INF/MANIFEST.MF") {
            let normalized = normalize_manifest_bytes(&entry_bytes, strict_manifest);
            manifest_sha1 = Some(ContentHash::from_bytes(
                normalized.as_bytes(),
                ContentHashAlgorithm::Blake3,
            ));
        } else {
            entries.insert(
                name,
                ContentHash::from_bytes(&entry_bytes, ContentHashAlgorithm::Blake3),
            );
        }
    }

    Ok(NormalizedJar {
        entries,
        manifest_sha1,
        total_entries,
    })
}

pub(in crate::jar_build::engine) fn normalize_manifest_bytes(
    bytes: &[u8],
    strict_manifest: bool,
) -> String {
    let text = String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if strict_manifest {
        return text;
    }

    let mut lines = Vec::new();
    let mut skipping_timestamp = false;
    for line in text.split('\n') {
        if skipping_timestamp && line.starts_with(' ') {
            continue;
        }
        skipping_timestamp = false;
        if line.starts_with("Implementation-Timestamp:") {
            skipping_timestamp = true;
            continue;
        }
        lines.push(line);
    }

    lines.join("\n")
}
