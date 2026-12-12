use eyre::Context as _;
use eyre::Result;
use eyre::ensure;
use sha2::Digest as _;
use sha2::Sha256;
use std::io::Cursor;
use std::io::Read as _;
use std::path::Path;
use zip::ZipArchive;

/// Extracts the primary Minecraft server JAR from a Mojang server bundler JAR
/// (`META-INF/MANIFEST.MF` `Bundler-Format: 1.0` + `META-INF/versions.list`),
/// verifying the extracted entry's SHA-256 digest in memory.
///
/// If the input archive is not a bundler JAR (no `Bundler-Format` header), returns
/// `Ok(None)` so callers can treat it as a plain server JAR.
///
/// # Errors
/// Returns an error if the archive is malformed, declares an unsupported bundler
/// format, lacks a `.jar` entry in `versions.list`, or fails SHA-256 verification.
pub fn extract_bundler_primary_jar(bundle_bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut archive = ZipArchive::new(Cursor::new(bundle_bytes))
        .wrap_err("Failed to open potential server bundler archive")?;

    let manifest_text = {
        let Ok(mut entry) = archive.by_name("META-INF/MANIFEST.MF") else {
            return Ok(None);
        };
        let mut text = String::new();
        entry.read_to_string(&mut text)?;
        text
    };

    let bundler_format = manifest_text
        .lines()
        .find_map(|line| line.strip_prefix("Bundler-Format:"))
        .map(str::trim);
    let Some(format_version) = bundler_format else {
        return Ok(None);
    };
    ensure!(
        format_version == "1.0",
        "Unsupported Mojang bundler format {format_version} (only 1.0 is supported)"
    );

    let versions_list = {
        let mut entry = archive
            .by_name("META-INF/versions.list")
            .wrap_err("Bundler archive is missing META-INF/versions.list")?;
        let mut text = String::new();
        entry.read_to_string(&mut text)?;
        text
    };

    let mut selected: Option<(&str, &str)> = None;
    for line in versions_list.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(expected_hash), Some(_id), Some(path), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            eyre::bail!("Malformed META-INF/versions.list line: {line}");
        };
        if Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
        {
            selected = Some((expected_hash, path));
            break;
        }
    }
    let (expected_hash, inner_path) =
        selected.ok_or_else(|| eyre::eyre!("No .jar entry found in META-INF/versions.list"))?;

    let entry_name = format!("META-INF/versions/{inner_path}");
    let mut inner_bytes = Vec::new();
    let mut entry = archive
        .by_name(&entry_name)
        .wrap_err_with(|| format!("Bundler entry {entry_name} not found"))?;
    entry.read_to_end(&mut inner_bytes)?;
    drop(entry);

    let actual_hash = format!("{:x}", Sha256::digest(&inner_bytes));
    ensure!(
        actual_hash.eq_ignore_ascii_case(expected_hash),
        "Bundler SHA-256 mismatch for {entry_name}: expected {expected_hash}, actual {actual_hash}"
    );
    Ok(Some(inner_bytes))
}
