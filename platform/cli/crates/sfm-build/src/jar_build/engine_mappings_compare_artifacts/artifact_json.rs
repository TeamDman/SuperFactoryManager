use eyre::Context as _;
use facet::Facet;
use std::fs;
use std::io::Cursor;
use std::io::Read as _;
use std::path::Path;
use zip::ZipArchive;

pub(in crate::jar_build::engine) fn read_json_file<T>(path: &Path) -> eyre::Result<T>
where
    T: Facet<'static>,
{
    let content = fs::read_to_string(path)
        .wrap_err_with(|| format!("Failed to read JSON file: {}", path.display()))?;
    facet_json::from_str(&content).wrap_err_with(|| format!("Failed to parse {}", path.display()))
}

pub(in crate::jar_build::engine) fn read_zip_json_entry<T>(
    path: &Path,
    entry_name: &str,
) -> eyre::Result<T>
where
    T: Facet<'static>,
{
    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to read zip archive {}", path.display()))?;
    let mut entry = archive
        .by_name(entry_name)
        .wrap_err_with(|| format!("Archive {} missing {entry_name}", path.display()))?;
    let mut content = String::new();
    entry
        .read_to_string(&mut content)
        .wrap_err_with(|| format!("Failed to read {entry_name} from {}", path.display()))?;
    facet_json::from_str(&content)
        .wrap_err_with(|| format!("Failed to parse {entry_name} from {}", path.display()))
}
