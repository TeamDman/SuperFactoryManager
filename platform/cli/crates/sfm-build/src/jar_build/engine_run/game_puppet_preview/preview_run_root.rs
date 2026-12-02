use chrono::Local;
use eyre::Context as _;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn create_game_puppet_preview_run_root(
    artifact_root: &Path,
    puppet_selection: Option<&str>,
) -> eyre::Result<(String, PathBuf)> {
    let run_parent = artifact_root.join("runs");
    fs::create_dir_all(&run_parent)
        .wrap_err_with(|| format!("Failed to create {}", run_parent.display()))?;

    let run_base = format!(
        "{}-{}",
        safe_game_puppet_preview_run_name(puppet_selection.unwrap_or("puppet")),
        Local::now().format("%Y%m%d-%H%M%S")
    );
    allocate_game_puppet_preview_run_root(&run_parent, &run_base)
}

fn allocate_game_puppet_preview_run_root(
    run_parent: &Path,
    run_base: &str,
) -> eyre::Result<(String, PathBuf)> {
    // A 16-character hint, 15-character full-year timestamp and fixed-width
    // counter keep every run ID inside the legacy Windows file-URL budget.
    eyre::ensure!(
        run_base.len() + 4 <= 36,
        "game-puppet preview run ID is too long"
    );
    for index in 0..1000_u32 {
        let run_id = format!("{run_base}-{index:03}");
        let candidate = run_parent.join(&run_id);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok((run_id, candidate)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error)
                    .wrap_err_with(|| format!("Failed to create {}", candidate.display()));
            }
        }
    }
    eyre::bail!(
        "Could not allocate a unique game-puppet preview run directory under {}",
        run_parent.display()
    );
}

fn safe_game_puppet_preview_run_name(value: &str) -> String {
    // Keep generated image paths below the legacy Windows file-URL boundary.
    // The report still carries complete puppet/capture identities in its
    // manifest and headings, so a compact run-directory hint is sufficient.
    const MAX_RUN_NAME_CHARS: usize = 16;
    let mut output = value
        .bytes()
        .map(|byte| {
            let byte = byte.to_ascii_lowercase();
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') {
                char::from(byte)
            } else {
                '-'
            }
        })
        .collect::<String>();
    output.truncate(MAX_RUN_NAME_CHARS);
    let output = output.trim_matches('-');
    if output.is_empty() {
        "puppet".to_string()
    } else {
        output.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::allocate_game_puppet_preview_run_root;
    use super::create_game_puppet_preview_run_root;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn preview_runs_receive_unique_nonce_directories() {
        let temporary = tempdir().expect("temporary artifact root");
        let artifact_root = temporary.path().join("game-test-preview");
        let (first_id, first_root) = create_game_puppet_preview_run_root(
            &artifact_root,
            Some("title_screen_command_palette_echo"),
        )
        .expect("first preview run directory");
        let (second_id, second_root) = create_game_puppet_preview_run_root(
            &artifact_root,
            Some("title_screen_command_palette_echo"),
        )
        .expect("second preview run directory");

        assert_ne!(first_id, second_id);
        assert!(first_root.is_dir());
        assert!(second_root.is_dir());
        assert!(first_id.starts_with("title_screen_com-"));
        assert!(second_id.starts_with("title_screen_com-"));
        assert!(first_id.len() <= 36);
        assert!(second_id.len() <= 36);
    }

    #[test]
    fn preview_run_collision_keeps_nonce_within_legacy_path_budget() {
        let temporary = tempdir().expect("temporary artifact root");
        let run_parent = temporary.path().join("runs");
        fs::create_dir(&run_parent).unwrap();
        let run_base = "title_screen_com-20260929-201530";
        assert_eq!(run_base.len(), 32);
        assert_eq!(format!("{run_base}-999").len(), 36);

        let (first_id, first_root) =
            allocate_game_puppet_preview_run_root(&run_parent, run_base).unwrap();
        let (second_id, second_root) =
            allocate_game_puppet_preview_run_root(&run_parent, run_base).unwrap();
        assert_eq!(first_id, format!("{run_base}-000"));
        assert_eq!(second_id, format!("{run_base}-001"));
        assert!(first_root.is_dir() && second_root.is_dir());
        assert!(first_id.len() <= 36 && second_id.len() <= 36);
    }
}
