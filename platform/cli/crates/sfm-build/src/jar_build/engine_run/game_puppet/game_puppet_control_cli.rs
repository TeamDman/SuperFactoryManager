use super::super::process::capture_process::run_command_capture_output;
use crate::cancellation::CancellationToken;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::RunKind;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

fn game_puppet_control_cli_paths(worktree_path: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let cli_root = worktree_path.join("platform/cli");
    let crate_dir =
        if !cli_root.join("sfm/Cargo.toml").is_file() || cli_root.join("Cargo.toml").is_file() {
            cli_root
        } else {
            cli_root.join("sfm")
        };
    let manifest = crate_dir.join("Cargo.toml");
    let target_dir = crate_dir.join("target");
    let executable = target_dir
        .join("debug")
        .join(format!("sfm{}", env::consts::EXE_SUFFIX));
    (manifest, target_dir, executable)
}

fn client_automation_requires_control_cli(kind: RunKind) -> bool {
    // Ambient client GameTests also use the checkout-local structured terminal
    // worker. Provision it for run-all as well as filtered runs; keep ordinary
    // interactive clients and dedicated servers independent of the CLI build.
    matches!(kind, RunKind::ClientPuppet | RunKind::GameTestPreview)
}

#[derive(Debug)]
pub(in crate::jar_build::engine::engine_run) struct GamePuppetControlCli {
    pub(in crate::jar_build::engine::engine_run) executable: PathBuf,
    /// Only an explicit override changes the source-navigation puppet's default source selection.
    source_root: Option<PathBuf>,
}

pub(in crate::jar_build::engine::engine_run) fn prepare_game_puppet_control_cli(
    host: &MinecraftToolchainEnvironment,
    worktree_path: &Path,
    kind: RunKind,
    source_root_override: Option<&Path>,
    dry_run: bool,
    cancellation_token: &CancellationToken,
) -> eyre::Result<Option<GamePuppetControlCli>> {
    if !(client_automation_requires_control_cli(kind)
        || matches!(kind, RunKind::Client) && source_root_override.is_some())
    {
        return Ok(None);
    }
    if let Some(executable) = host.container_control_cli()? {
        let source_root = source_root_override.map(Path::canonicalize).transpose()?;
        return Ok(Some(GamePuppetControlCli {
            executable: executable.to_owned(),
            source_root,
        }));
    }
    let requested_root = source_root_override.unwrap_or(worktree_path);
    eyre::ensure!(
        !requested_root.as_os_str().is_empty(),
        "SFM control CLI source root must not be empty"
    );
    let source_root = requested_root.canonicalize().wrap_err_with(|| {
        format!(
            "Cannot resolve SFM control CLI source root {}",
            requested_root.display()
        )
    })?;
    let (manifest, target_dir, executable) = game_puppet_control_cli_paths(&source_root);
    if !manifest.is_file() {
        eyre::bail!(
            "SFM control CLI source root requires the manifest at {}",
            manifest.display()
        );
    }
    let lockfile = manifest.with_file_name("Cargo.lock");
    if !lockfile.is_file() {
        eyre::bail!(
            "SFM control CLI requires its existing lockfile at {}",
            lockfile.display()
        );
    }
    let mut prepared = GamePuppetControlCli {
        executable,
        source_root: source_root_override.map(|_| source_root.clone()),
    };
    if dry_run {
        return Ok(Some(prepared));
    }

    tracing::info!(target: ENGINE_TRACE_TARGET,
        source_root = %source_root.display(),
        manifest = %manifest.display(),
        executable = %prepared.executable.display(),
        "Building source-selected SFM control CLI"
    );
    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--locked")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--bin")
        .arg("sfm")
        .arg("--target-dir")
        .arg(&target_dir)
        .current_dir(&source_root);
    let output = run_command_capture_output(cancellation_token, &mut command, "sfm-control-cli")?;
    cancellation_token.bail_if_cancelled()?;
    if !output.status.success() {
        eyre::bail!(
            "Failed to build SFM control CLI at {}: {}{}\n\
             This build uses --locked --offline. To restore missing pinned dependencies, run with network access:\n  {}\n\
             Then retry the original command using the same CARGO_HOME.",
            manifest.display(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
            control_cli_locked_fetch_command(&manifest),
        );
    }
    prepared.executable = prepared.executable.canonicalize().wrap_err_with(|| {
        format!(
            "SFM control CLI build did not produce {}",
            prepared.executable.display()
        )
    })?;
    Ok(Some(prepared))
}

fn control_cli_locked_fetch_command(manifest: &Path) -> String {
    let manifest = manifest.display().to_string();
    #[cfg(windows)]
    let quoted = manifest.replace('\'', "''");
    #[cfg(not(windows))]
    let quoted = manifest.replace('\'', "'\"'\"'");
    format!("cargo fetch --locked --manifest-path '{quoted}'")
}

pub(in crate::jar_build::engine::engine_run) fn apply_game_puppet_control_cli_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    control_cli: Option<&GamePuppetControlCli>,
) {
    let Some(control_cli) = control_cli else {
        return;
    };
    if !(client_automation_requires_control_cli(kind)
        || matches!(kind, RunKind::Client) && control_cli.source_root.is_some())
    {
        return;
    }
    properties.insert(
        "sfm.controlCliExecutable".to_string(),
        control_cli.executable.display().to_string(),
    );
    if let Some(source_root) = &control_cli.source_root {
        properties.insert(
            "sfm.controlCliSourceRoot".to_string(),
            source_root.display().to_string(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::GamePuppetControlCli;
    use super::apply_game_puppet_control_cli_property;
    use super::client_automation_requires_control_cli;
    use super::control_cli_locked_fetch_command;
    use super::game_puppet_control_cli_paths;
    use super::prepare_game_puppet_control_cli;
    use crate::cancellation::CancellationToken;
    use crate::jar_build::MinecraftToolchainEnvironment;
    use crate::jar_build::RunKind;
    use std::collections::BTreeMap;
    use std::env::consts::EXE_SUFFIX;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn control_cli_cache_recovery_command_quotes_the_selected_manifest() {
        let manifest = Path::new("D:/SFM's worktree/$preserved/platform/cli/Cargo.toml");
        let command = control_cli_locked_fetch_command(manifest);
        #[cfg(windows)]
        assert_eq!(
            command,
            "cargo fetch --locked --manifest-path 'D:/SFM''s worktree/$preserved/platform/cli/Cargo.toml'"
        );
        #[cfg(not(windows))]
        assert_eq!(
            command,
            "cargo fetch --locked --manifest-path 'D:/SFM'\"'\"'s worktree/$preserved/platform/cli/Cargo.toml'"
        );
    }

    #[test]
    fn game_puppet_control_cli_is_checkout_scoped_and_explicitly_published() {
        let checkout = Path::new("D:/example/sfm/1.19.2");
        let (manifest, target_dir, executable) = game_puppet_control_cli_paths(checkout);
        assert_eq!(manifest, checkout.join("platform/cli/Cargo.toml"));
        assert_eq!(target_dir, checkout.join("platform/cli/target"));
        assert_eq!(
            executable,
            target_dir.join("debug").join(format!("sfm{EXE_SUFFIX}"))
        );
        let control_cli = GamePuppetControlCli {
            executable: executable.clone(),
            source_root: None,
        };

        let mut properties = BTreeMap::new();
        apply_game_puppet_control_cli_property(
            &mut properties,
            RunKind::GameTestPreview,
            Some(&control_cli),
        );
        assert_eq!(
            properties.get("sfm.controlCliExecutable"),
            Some(&executable.display().to_string())
        );
        assert!(!properties.contains_key("sfm.controlCliSourceRoot"));

        let mut ordinary_client_properties = BTreeMap::new();
        apply_game_puppet_control_cli_property(
            &mut ordinary_client_properties,
            RunKind::Client,
            Some(&control_cli),
        );
        assert!(ordinary_client_properties.is_empty());
    }

    #[test]
    fn ambient_client_tests_provision_and_publish_the_same_control_cli_as_puppets() {
        let (_, _, executable) = game_puppet_control_cli_paths(Path::new("example-checkout"));
        let control_cli = GamePuppetControlCli {
            executable: executable.clone(),
            source_root: None,
        };
        for kind in [RunKind::ClientPuppet, RunKind::GameTestPreview] {
            assert!(client_automation_requires_control_cli(kind));
            let mut properties = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut properties, kind, Some(&control_cli));
            assert_eq!(
                properties.get("sfm.controlCliExecutable"),
                Some(&executable.display().to_string())
            );
            let mut missing = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut missing, kind, None);
            assert!(missing.is_empty());
        }
        for kind in [
            RunKind::Client,
            RunKind::ClientSmoke,
            RunKind::Server,
            RunKind::GameTestServer,
            RunKind::Data,
            RunKind::Test,
        ] {
            assert!(!client_automation_requires_control_cli(kind));
            let mut properties = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut properties, kind, Some(&control_cli));
            assert!(properties.is_empty());
        }
    }

    #[test]
    fn control_cli_source_override_dry_run_does_not_need_destination_manifests_or_build() {
        let directory = tempdir().unwrap();
        let baseline = directory.path().join("baseline");
        let destination = directory.path().join("destination");
        fs::create_dir_all(&destination).unwrap();
        let (manifest, target, _) = game_puppet_control_cli_paths(&baseline);
        fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        // These deliberately cannot build. A dry run must only validate the existing inputs.
        fs::write(&manifest, "unchanged manifest").unwrap();
        let lockfile = manifest.with_file_name("Cargo.lock");
        fs::write(&lockfile, "unchanged lockfile").unwrap();
        let source_root = baseline.canonicalize().unwrap();
        let (_, _, expected_executable) = game_puppet_control_cli_paths(&source_root);
        for kind in [
            RunKind::Client,
            RunKind::ClientPuppet,
            RunKind::GameTestPreview,
        ] {
            let prepared = prepare_game_puppet_control_cli(
                &MinecraftToolchainEnvironment::default(),
                &destination,
                kind,
                Some(&baseline),
                true,
                &CancellationToken::new(),
            )
            .unwrap()
            .unwrap();
            assert_eq!(prepared.executable, expected_executable);
            assert_eq!(prepared.source_root.as_ref(), Some(&source_root));
            let mut properties = BTreeMap::new();
            apply_game_puppet_control_cli_property(&mut properties, kind, Some(&prepared));
            assert_eq!(
                properties["sfm.controlCliExecutable"],
                expected_executable.display().to_string()
            );
            assert_eq!(
                properties["sfm.controlCliSourceRoot"],
                source_root.display().to_string()
            );
        }
        assert!(!target.exists(), "dry run must not start Cargo");
        assert!(!destination.join("platform").exists());
        assert_eq!(fs::read_to_string(manifest).unwrap(), "unchanged manifest");
        assert_eq!(fs::read_to_string(lockfile).unwrap(), "unchanged lockfile");
        let error = prepare_game_puppet_control_cli(
            &MinecraftToolchainEnvironment::default(),
            &destination,
            RunKind::ClientPuppet,
            None,
            true,
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Cargo.toml"), "{error}");
    }

    #[test]
    fn control_cli_source_override_rejects_missing_inputs_without_fallback() {
        let directory = tempdir().unwrap();
        let source = directory.path().join("source");
        let (manifest, _, _) = game_puppet_control_cli_paths(&source);
        fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        fs::write(&manifest, "manifest").unwrap();
        let error = prepare_game_puppet_control_cli(
            &MinecraftToolchainEnvironment::default(),
            directory.path(),
            RunKind::ClientPuppet,
            Some(&source),
            true,
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("Cargo.lock"), "{error}");
        for invalid in [directory.path().join("missing"), PathBuf::new()] {
            drop(
                prepare_game_puppet_control_cli(
                    &MinecraftToolchainEnvironment::default(),
                    &source,
                    RunKind::ClientPuppet,
                    Some(&invalid),
                    true,
                    &CancellationToken::new(),
                )
                .unwrap_err(),
            );
        }
        assert!(
            prepare_game_puppet_control_cli(
                &MinecraftToolchainEnvironment::default(),
                directory.path(),
                RunKind::Client,
                None,
                true,
                &CancellationToken::new(),
            )
            .unwrap()
            .is_none()
        );
    }
}
