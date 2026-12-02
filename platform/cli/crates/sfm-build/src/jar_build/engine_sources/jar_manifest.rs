use eyre::Context;
use eyre::Result;
use std::fs;
use std::io::Cursor;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub(in crate::jar_build::engine) fn read_main_class(path: &Path) -> Result<String> {
    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to read zip archive {}", path.display()))?;
    let mut manifest = archive
        .by_name("META-INF/MANIFEST.MF")
        .wrap_err_with(|| format!("Tool jar {} has no manifest", path.display()))?;
    let mut content = String::new();
    manifest
        .read_to_string(&mut content)
        .wrap_err_with(|| format!("Failed to read manifest from {}", path.display()))?;
    manifest_attribute(&content, "Main-Class")
        .ok_or_else(|| eyre::eyre!("Tool jar {} has no Main-Class", path.display()))
}

pub(super) fn manifest_attribute(content: &str, key: &str) -> Option<String> {
    let mut unfolded: Vec<String> = Vec::new();
    for line in content.lines() {
        if let Some(continuation) = line.strip_prefix(' ') {
            if let Some(last) = unfolded.last_mut() {
                last.push_str(continuation);
            }
        } else {
            unfolded.push(line.to_string());
        }
    }

    let prefix = format!("{key}:");
    unfolded
        .iter()
        .find_map(|line| line.strip_prefix(&prefix).map(str::trim))
        .map(str::to_string)
}
