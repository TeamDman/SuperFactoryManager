use crate::JarEntry;
use eyre::Context as _;
use eyre::Result;
use flate2::Compression;
use flate2::Crc;
use flate2::write::DeflateEncoder;
use rayon::prelude::IntoParallelIterator as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::fs;
use std::io::Cursor;
use std::io::Read as _;
use std::io::Write as _;
use std::mem::take;
use std::path::Path;
use std::str::from_utf8;
use zip::ZipArchive;

type CompressedEntry<'a> = (&'a str, u16, u32, u32, Vec<u8>);

/// Parallel in-memory JAR/ZIP archive reader and writer.
///
/// Decompresses entries across all CPU cores on read (using independent `ZipArchive`
/// cursors over the shared in-memory slice) and deflates entries across all CPU cores
/// on write before emitting standard deterministic ZIP framing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct JarArchive {
    pub entries: Vec<JarEntry>,
}

impl JarArchive {
    /// Reads all regular file entries from a JAR/ZIP file on disk in parallel.
    ///
    /// # Errors
    /// Returns an error if the file cannot be read or is not a valid ZIP archive.
    pub fn read_from_path(path: &Path) -> Result<Self> {
        let bytes =
            fs::read(path).wrap_err_with(|| format!("Failed to read JAR {}", path.display()))?;
        Self::read_from_bytes(&bytes)
            .wrap_err_with(|| format!("Failed to parse JAR {}", path.display()))
    }

    /// Reads all regular file entries from an in-memory JAR/ZIP slice in parallel.
    ///
    /// # Errors
    /// Returns an error if the archive cannot be parsed or any entry fails decompression.
    pub fn read_from_bytes(bytes: &[u8]) -> Result<Self> {
        let entry_count = {
            let archive = ZipArchive::new(Cursor::new(bytes))?;
            archive.len()
        };

        // Process chunks of indices per Rayon task so each worker opens ZipArchive once.
        let chunk_size = (entry_count / rayon::current_num_threads().max(1)).clamp(32, 512);
        let ranges: Vec<(usize, usize)> = (0..entry_count)
            .step_by(chunk_size)
            .map(|start| (start, (start + chunk_size).min(entry_count)))
            .collect();

        let chunks: Vec<Result<Vec<JarEntry>>> = ranges
            .into_par_iter()
            .map(|(start, end)| {
                let mut archive = ZipArchive::new(Cursor::new(bytes))?;
                let mut local = Vec::with_capacity(end - start);
                for index in start..end {
                    let mut entry = archive.by_index(index)?;
                    let name = entry.name().replace('\\', "/");
                    if name.ends_with('/') {
                        continue;
                    }
                    let mut data = Vec::with_capacity(
                        usize::try_from(entry.size())
                            .unwrap_or(0)
                            .min(16 * 1024 * 1024),
                    );
                    entry.read_to_end(&mut data)?;
                    local.push(JarEntry { name, bytes: data });
                }
                Ok(local)
            })
            .collect();

        let mut entries = Vec::with_capacity(entry_count);
        for chunk in chunks {
            entries.extend(chunk?);
        }
        Ok(Self { entries })
    }

    /// Compresses all entries in parallel and writes a deterministic ZIP/JAR file to disk.
    ///
    /// # Errors
    /// Returns an error if compression fails or the file cannot be written.
    pub fn write_to_path(&self, path: &Path, compression: Compression) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = self.write_to_bytes(compression)?;
        fs::write(path, bytes).wrap_err_with(|| format!("Failed to write JAR {}", path.display()))
    }

    /// Compresses all entries in parallel and returns complete deterministic ZIP bytes.
    ///
    /// Uses fixed DOS timestamp (`1980-01-01 00:00:00`, zeroed) for deterministic output.
    ///
    /// # Errors
    /// Returns an error if any entry exceeds 32-bit ZIP limits or deflate fails.
    pub fn write_to_bytes(&self, compression: Compression) -> Result<Vec<u8>> {
        let compressed: Vec<Result<CompressedEntry<'_>>> = self
            .entries
            .par_iter()
            .map(|entry| compress_entry(entry, compression))
            .collect();

        let mut prepared = Vec::with_capacity(compressed.len());
        let mut estimated_size = 64_usize;
        for item in compressed {
            let item = item?;
            estimated_size += 30 + item.0.len() + item.4.len() + 46 + item.0.len();
            prepared.push(item);
        }

        let mut output = Vec::with_capacity(estimated_size);
        let mut central_directory = Vec::with_capacity(prepared.len() * 80);

        for (name, method, crc32, uncompressed_len, payload) in &prepared {
            let local_header_offset =
                u32::try_from(output.len()).wrap_err("ZIP archive exceeds 4 GiB offset limit")?;
            let name_bytes = name.as_bytes();
            let name_len = u16::try_from(name_bytes.len())
                .wrap_err_with(|| format!("ZIP entry name too long: {name}"))?;
            let compressed_len = u32::try_from(payload.len())
                .wrap_err_with(|| format!("ZIP compressed entry exceeds 4 GiB: {name}"))?;

            // Local file header (30 bytes + filename + payload)
            output.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
            output.extend_from_slice(&20_u16.to_le_bytes()); // version needed (2.0)
            output.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 filename flag
            output.extend_from_slice(&method.to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes()); // mod time
            output.extend_from_slice(&0x0021_u16.to_le_bytes()); // mod date (1980-01-01)
            output.extend_from_slice(&crc32.to_le_bytes());
            output.extend_from_slice(&compressed_len.to_le_bytes());
            output.extend_from_slice(&uncompressed_len.to_le_bytes());
            output.extend_from_slice(&name_len.to_le_bytes());
            output.extend_from_slice(&0_u16.to_le_bytes()); // extra len
            output.extend_from_slice(name_bytes);
            output.extend_from_slice(payload);

            // Central directory header (46 bytes + filename)
            central_directory.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
            central_directory.extend_from_slice(&20_u16.to_le_bytes()); // version made by
            central_directory.extend_from_slice(&20_u16.to_le_bytes()); // version needed
            central_directory.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 flag
            central_directory.extend_from_slice(&method.to_le_bytes());
            central_directory.extend_from_slice(&0_u16.to_le_bytes());
            central_directory.extend_from_slice(&0x0021_u16.to_le_bytes());
            central_directory.extend_from_slice(&crc32.to_le_bytes());
            central_directory.extend_from_slice(&compressed_len.to_le_bytes());
            central_directory.extend_from_slice(&uncompressed_len.to_le_bytes());
            central_directory.extend_from_slice(&name_len.to_le_bytes());
            central_directory.extend_from_slice(&0_u16.to_le_bytes()); // extra len
            central_directory.extend_from_slice(&0_u16.to_le_bytes()); // comment len
            central_directory.extend_from_slice(&0_u16.to_le_bytes()); // disk number
            central_directory.extend_from_slice(&0_u16.to_le_bytes()); // internal attrs
            central_directory.extend_from_slice(&0_u32.to_le_bytes()); // external attrs
            central_directory.extend_from_slice(&local_header_offset.to_le_bytes());
            central_directory.extend_from_slice(name_bytes);
        }

        let central_offset = u32::try_from(output.len())
            .wrap_err("ZIP central directory exceeds 4 GiB offset limit")?;
        let central_size = u32::try_from(central_directory.len())
            .wrap_err("ZIP central directory exceeds 4 GiB size limit")?;
        let entry_count =
            u16::try_from(prepared.len()).wrap_err("ZIP archive exceeds 65535 entries")?;

        output.extend_from_slice(&central_directory);

        // End of central directory record (22 bytes)
        output.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes()); // disk number
        output.extend_from_slice(&0_u16.to_le_bytes()); // disk with central dir
        output.extend_from_slice(&entry_count.to_le_bytes());
        output.extend_from_slice(&entry_count.to_le_bytes());
        output.extend_from_slice(&central_size.to_le_bytes());
        output.extend_from_slice(&central_offset.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes()); // comment len

        Ok(output)
    }

    /// Removes JAR signature files (`META-INF/*.SF`, `*.RSA`, `*.DSA`, `*.EC`, `META-INF/SIG-*`)
    /// and strips per-entry digest stanzas from `META-INF/MANIFEST.MF` so modified or remapped
    /// archives do not fail JVM `JarVerifier` signature checks.
    pub fn strip_signatures(&mut self) {
        self.entries
            .retain(|entry| !is_jar_signature_entry(&entry.name));
        for entry in &mut self.entries {
            if entry.name.eq_ignore_ascii_case("META-INF/MANIFEST.MF")
                && let Ok(text) = from_utf8(&entry.bytes)
            {
                entry.bytes = strip_manifest_digests(text).into_bytes();
            }
        }
    }
}

/// Returns `true` for JAR signature metadata entries directly under `META-INF/`.
#[must_use]
pub(crate) fn is_jar_signature_entry(name: &str) -> bool {
    let Some(rest) = name
        .get(..9)
        .filter(|prefix| prefix.eq_ignore_ascii_case("META-INF/"))
        .map(|_| &name[9..])
    else {
        return false;
    };
    if rest.contains('/') {
        return false;
    }
    if rest
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("SIG-"))
    {
        return true;
    }
    Path::new(rest).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("sf")
            || ext.eq_ignore_ascii_case("rsa")
            || ext.eq_ignore_ascii_case("dsa")
            || ext.eq_ignore_ascii_case("ec")
    })
}

fn is_manifest_digest_header(header_name: &str) -> bool {
    let lower = header_name.to_ascii_lowercase();
    lower.ends_with("-digest")
        || lower.ends_with("-digest-manifest")
        || lower.ends_with("-digest-manifest-main-attributes")
        || lower == "digest-algorithms"
        || lower == "magic"
}

fn strip_manifest_digests(manifest: &str) -> String {
    let normalized = manifest.replace("\r\n", "\n").replace('\r', "\n");
    let mut raw_sections: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in normalized.split('\n') {
        if line.is_empty() {
            if !current.is_empty() {
                raw_sections.push(take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        raw_sections.push(current);
    }

    let mut kept_sections: Vec<String> = Vec::new();
    for (section_idx, section_lines) in raw_sections.into_iter().enumerate() {
        let mut headers: Vec<Vec<&str>> = Vec::new();
        for line in section_lines {
            if line.starts_with(' ')
                && let Some(prev) = headers.last_mut()
            {
                prev.push(line);
            } else {
                headers.push(vec![line]);
            }
        }

        let mut kept_headers: Vec<Vec<&str>> = Vec::new();
        let mut has_name = false;
        let mut has_non_name = false;
        for header in headers {
            let key = header
                .first()
                .and_then(|line| line.split_once(':'))
                .map_or("", |(k, _)| k.trim());
            if is_manifest_digest_header(key) {
                continue;
            }
            if key.eq_ignore_ascii_case("Name") {
                has_name = true;
            } else if !key.is_empty() {
                has_non_name = true;
            }
            kept_headers.push(header);
        }

        if section_idx > 0 && has_name && !has_non_name {
            continue;
        }
        if !kept_headers.is_empty() {
            let mut section_out = String::new();
            for header in kept_headers {
                for line in header {
                    section_out.push_str(line);
                    section_out.push_str("\r\n");
                }
            }
            kept_sections.push(section_out);
        }
    }

    kept_sections.join("\r\n")
}

fn compress_entry(entry: &JarEntry, compression: Compression) -> Result<CompressedEntry<'_>> {
    let uncompressed_len = u32::try_from(entry.bytes.len())
        .wrap_err_with(|| format!("ZIP entry exceeds 4 GiB: {}", entry.name))?;
    let mut crc = Crc::new();
    crc.update(&entry.bytes);
    let crc32 = crc.sum();

    if compression == Compression::none() || entry.bytes.is_empty() {
        return Ok((
            entry.name.as_str(),
            0,
            crc32,
            uncompressed_len,
            entry.bytes.clone(),
        ));
    }

    let mut encoder = DeflateEncoder::new(Vec::with_capacity(entry.bytes.len() / 2), compression);
    encoder.write_all(&entry.bytes)?;
    let deflated = encoder.finish()?;
    if deflated.len() < entry.bytes.len() {
        Ok((entry.name.as_str(), 8, crc32, uncompressed_len, deflated))
    } else {
        Ok((
            entry.name.as_str(),
            0,
            crc32,
            uncompressed_len,
            entry.bytes.clone(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_signatures_removes_sig_files_and_manifest_digests_only() {
        let manifest = concat!(
            "Manifest-Version: 1.0\r\n",
            "Specification-Title: forge\r\n",
            "FMLModType: MOD\r\n",
            "\r\n",
            "Name: net/minecraftforge/common/extensions/IForgePlayer.class\r\n",
            "SHA-384-Digest: abcdef0123456789\r\n",
            " continuationline==\r\n",
            "\r\n",
            "Name: net/minecraftforge/common/\r\n",
            "Sealed: true\r\n",
            "SHA-256-Digest: deadbeef==\r\n",
        );
        let mut archive = JarArchive {
            entries: vec![
                JarEntry {
                    name: "META-INF/MANIFEST.MF".to_owned(),
                    bytes: manifest.as_bytes().to_vec(),
                },
                JarEntry {
                    name: "META-INF/FORGE.SF".to_owned(),
                    bytes: b"sig".to_vec(),
                },
                JarEntry {
                    name: "META-INF/FORGE.RSA".to_owned(),
                    bytes: b"rsa".to_vec(),
                },
                JarEntry {
                    name: "META-INF/SIG-TEST".to_owned(),
                    bytes: b"sig2".to_vec(),
                },
                JarEntry {
                    name: "META-INF/mods.toml".to_owned(),
                    bytes: b"modLoader=\"javafml\"".to_vec(),
                },
                JarEntry {
                    name: "META-INF/services/com.example.Spi".to_owned(),
                    bytes: b"com.example.Impl".to_vec(),
                },
            ],
        };

        archive.strip_signatures();

        let names: Vec<&str> = archive.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "META-INF/MANIFEST.MF",
                "META-INF/mods.toml",
                "META-INF/services/com.example.Spi",
            ]
        );
        let cleaned = from_utf8(&archive.entries[0].bytes).unwrap_or("");
        assert!(cleaned.contains("Manifest-Version: 1.0"));
        assert!(cleaned.contains("Specification-Title: forge"));
        assert!(cleaned.contains("FMLModType: MOD"));
        assert!(cleaned.contains("Name: net/minecraftforge/common/"));
        assert!(cleaned.contains("Sealed: true"));
        assert!(!cleaned.contains("IForgePlayer.class"));
        assert!(!cleaned.contains("SHA-384-Digest"));
        assert!(!cleaned.contains("continuationline"));
        assert!(!cleaned.contains("SHA-256-Digest"));
    }
}
