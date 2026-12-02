use chrono::Utc;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::id as process_id;

pub(super) const SCHEMA: &str = "sfm:check_everything_native@2";

pub(super) fn stamp() -> String {
    Utc::now().format("%Y%m%dT%H%M%S%.3fZ").to_string()
}

pub(super) fn write_new_json<T: for<'a> Facet<'a>>(path: &Path, value: &T) -> Result<()> {
    ensure!(!path.exists(), "receipt collision: {}", path.display());
    let temporary = path.with_extension(format!(
        "writing-{}-{}",
        process_id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    file.write_all(facet_json::to_string_pretty(value)?.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    fs::rename(&temporary, path)?;
    Ok(())
}
