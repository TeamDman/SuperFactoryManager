use crate::jar_build::RunAction;
use crate::jar_build::RunKind;
use eyre::Context as _;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine::engine_run) fn clean_client_automation_world(
    minecraft_dir: &Path,
    working_dir: &Path,
    kind: RunKind,
) -> eyre::Result<()> {
    let expected_working_dir = match kind {
        RunKind::ClientPuppet => "runClientPuppet",
        RunKind::GameTestPreview => "runGameTestPreview",
        _ => {
            eyre::bail!("Refusing to clean world for non-client-automation run kind");
        }
    };
    if working_dir.file_name().and_then(|name| name.to_str()) != Some(expected_working_dir)
        || !working_dir.starts_with(minecraft_dir)
    {
        eyre::bail!(
            "Refusing to clean unexpected client automation working directory: {}",
            working_dir.display()
        );
    }

    let saves_dir = working_dir.join("saves");
    match kind {
        RunKind::ClientPuppet => {
            let world_dir = saves_dir.join("sfm_client_puppet");
            if world_dir.exists() {
                fs::remove_dir_all(&world_dir)
                    .wrap_err_with(|| format!("Failed to remove {}", world_dir.display()))?;
            }
        }
        RunKind::GameTestPreview if saves_dir.is_dir() => {
            for entry in fs::read_dir(&saves_dir)
                .wrap_err_with(|| format!("Failed to read {}", saves_dir.display()))?
            {
                let entry = entry?;
                let file_name = entry.file_name();
                let name = file_name.to_string_lossy();
                if name.starts_with("sfm_game_puppet_") && entry.file_type()?.is_dir() {
                    let world_dir = entry.path();
                    fs::remove_dir_all(&world_dir)
                        .wrap_err_with(|| format!("Failed to remove {}", world_dir.display()))?;
                }
            }
        }
        RunKind::GameTestPreview => {}
        _ => unreachable!("run kind validated above"),
    }
    let screenshots_dir = working_dir.join("screenshots");
    if matches!(kind, RunKind::GameTestPreview) && screenshots_dir.exists() {
        fs::remove_dir_all(&screenshots_dir)
            .wrap_err_with(|| format!("Failed to remove {}", screenshots_dir.display()))?;
    }
    let puppet_artifacts_dir = working_dir.join("puppet-artifacts");
    if matches!(kind, RunKind::GameTestPreview) && puppet_artifacts_dir.exists() {
        fs::remove_dir_all(&puppet_artifacts_dir)
            .wrap_err_with(|| format!("Failed to remove {}", puppet_artifacts_dir.display()))?;
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn preview_runtime_owns_capture_options(
    kind: RunKind,
    minecraft_version: &str,
    is_development: bool,
    selected_runtime_restoration: bool,
) -> bool {
    // Only selected source classes that restore runtime options may own them.
    // A projection directory name alone cannot grant this behavior.
    matches!(kind, RunKind::GameTestPreview)
        && matches!(minecraft_version, "1.19.2" | "1.21.1")
        && is_development
        && selected_runtime_restoration
}

pub(in crate::jar_build::engine) fn prepare_client_automation_options(
    minecraft_dir: &Path,
    working_dir: &Path,
    action: &RunAction,
    runtime_owns_capture_options: bool,
) -> eyre::Result<Option<PathBuf>> {
    let kind = action.kind();
    if !matches!(
        kind,
        RunKind::ClientSmoke | RunKind::ClientPuppet | RunKind::GameTestPreview
    ) {
        return Ok(None);
    }
    if !working_dir.starts_with(minecraft_dir) {
        eyre::bail!(
            "Refusing to prepare client automation options outside minecraft dir: {}",
            working_dir.display()
        );
    }

    let options_path = working_dir.join("options.txt");
    let existing = match fs::read_to_string(&options_path) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            return Err(err).wrap_err_with(|| format!("Failed to read {}", options_path.display()));
        }
    };
    let mut updated = set_minecraft_option(&existing, "onboardAccessibility", "false");
    updated = set_minecraft_option(&updated, "narrator", "0");
    if !(matches!(kind, RunKind::GameTestPreview) && runtime_owns_capture_options) {
        // Older automation runtimes still need their dedicated options prepared.
        // The scoped preview lease instead captures these values before changing
        // them in memory, so its completion/handoff restores the actual baseline.
        updated = set_minecraft_option(&updated, "pauseOnLostFocus", "false");
        updated = set_minecraft_option(&updated, "enableVsync", "false");
        updated = set_minecraft_option(&updated, "maxFps", "260");
    }
    updated = set_minecraft_option(&updated, "tutorialStep", "none");
    if let RunAction::GameTestPreview(options) = action {
        let master_volume = if options.game_puppet_mute {
            "0.0"
        } else {
            "1.0"
        };
        updated = set_minecraft_option(&updated, "soundCategory_master", master_volume);
    }
    fs::write(&options_path, updated)
        .wrap_err_with(|| format!("Failed to write {}", options_path.display()))?;
    Ok(Some(options_path))
}

pub(in crate::jar_build::engine) fn set_minecraft_option(
    content: &str,
    key: &str,
    value: &str,
) -> String {
    let prefix = format!("{key}:");
    let mut found = false;
    let mut lines = content
        .lines()
        .map(|line| {
            if line.starts_with(&prefix) {
                found = true;
                format!("{prefix}{value}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>();
    if !found {
        lines.push(format!("{prefix}{value}"));
    }
    let mut output = lines.join("\n");
    output.push('\n');
    output
}
