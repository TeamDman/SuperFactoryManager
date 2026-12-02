use crate::jar_build::build_snapshot_receipt::ensure_owned_directory;
use crate::source_projection;
use eyre::Context as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

pub(in crate::jar_build::engine) fn prepare_gametest_loader_config(
    session_dir: &Path,
    working_dir: &Path,
    minecraft_version: &str,
) -> eyre::Result<()> {
    if minecraft_version == "1.20.1" {
        // FTB Teams and other mods register Architectury listeners during parallel construction.
        // The 1.20.1 EventFactory mutates the same ArrayList from different loader workers.
        let config = working_dir.join("config");
        ensure_owned_directory(session_dir, &config)?;
        fs::File::create_new(config.join("fml.toml"))?.write_all(b"maxThreads = 1\n")?;
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn clean_gametest_server_world(
    session_dir: &Path,
    working_dir: &Path,
) -> eyre::Result<()> {
    if working_dir != session_dir.join("runGameTest")
        || session_dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.starts_with("session-"))
        || session_dir
            .parent()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            != Some("launches")
    {
        eyre::bail!(
            "Refusing to clean unexpected game-test working directory: {}",
            working_dir.display()
        );
    }
    ensure_owned_directory(session_dir, working_dir)?;
    let world_dir = working_dir.join("gametestserver");
    if world_dir.exists() {
        let metadata = fs::symlink_metadata(&world_dir)?;
        eyre::ensure!(
            metadata.is_dir() && !source_projection::checked_path::is_reparse(&metadata),
            "Refusing to clean linked or non-directory game-test world: {}",
            world_dir.display()
        );
        fs::remove_dir_all(&world_dir)
            .wrap_err_with(|| format!("Failed to remove {}", world_dir.display()))?;
    }
    fs::write(
        working_dir.join("server.properties"),
        b"level-name=gametestserver\nlevel-type=minecraft\\:flat\n",
    )?;
    Ok(())
}
