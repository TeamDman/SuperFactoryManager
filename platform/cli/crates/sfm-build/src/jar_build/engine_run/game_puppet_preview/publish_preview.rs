use super::game_puppet_preview_artifact::GamePuppetPreviewArtifact;
use super::game_puppet_preview_capture_metadata::parse_game_puppet_capture_metadata;
use super::game_puppet_preview_manifest::render_game_puppet_preview_manifest;
use super::game_puppet_preview_terminal_artifact::GamePuppetPreviewTerminalArtifact;
use super::game_puppet_preview_terminal_artifact_metadata::parse_game_puppet_terminal_artifact_metadata;
use super::game_puppet_preview_viewport_crop::captioned_viewport_geometry;
use super::game_puppet_preview_viewport_crop::png_dimensions;
use super::preview_contact_sheet::render_game_puppet_preview_contact_sheet;
use super::preview_data_artifacts::publish_game_puppet_data_artifacts;
use super::preview_names::game_puppet_preview_artifact_file_name;
use super::preview_names::game_puppet_preview_terminal_artifact_file_name;
use super::preview_names::is_safe_preview_name;
use super::preview_names::is_safe_terminal_artifact_file_name;
use super::preview_names::is_safe_variant_id;
use super::preview_run_root::create_game_puppet_preview_run_root;
use crate::jar_build::RunOptions;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::game_puppet_preview_artifact_root;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use crate::jar_build::projection_preview_artifact_root;
use eyre::Context as _;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn publish_owned_preview_console(
    console_log: &Path,
    minecraft_dir: &Path,
) -> eyre::Result<()> {
    if console_log.is_file() {
        let artifacts = projection_preview_artifact_root(minecraft_dir);
        fs::create_dir_all(&artifacts)?;
        fs::copy(console_log, artifacts.join("console.log"))?;
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "Preview publishing keeps validation, copying, and manifest assembly visible together."
)]
pub(in crate::jar_build::engine::engine_run) fn publish_game_puppet_preview_artifacts(
    plan: &BuildPlan,
    working_dir: &Path,
    run_options: &RunOptions,
    launch_output: &str,
) -> eyre::Result<PathBuf> {
    plan.recheck_named_inputs()?;
    let staging_dir = working_dir.join("screenshots");
    if !staging_dir.is_dir() {
        eyre::bail!(
            "runGameTestPreview completed without a screenshot staging directory: {}",
            staging_dir.display()
        );
    }
    let artifact_root = if plan.identity.is_catalog_owned() {
        projection_preview_artifact_root(&plan.minecraft_dir)
    } else {
        game_puppet_preview_artifact_root(plan.repository_root())
    };
    fs::create_dir_all(&artifact_root)
        .wrap_err_with(|| format!("Failed to create {}", artifact_root.display()))?;
    let (_preview_run_id, preview_run_root) = create_game_puppet_preview_run_root(
        &artifact_root,
        run_options.game_puppet_filter.as_deref(),
    )?;
    let preview_run_relative_root = preview_run_root
        .strip_prefix(&artifact_root)
        .map(PathBuf::from)
        .wrap_err("Game-puppet preview run directory escaped the artifact root")?;

    let mut staging_paths = fs::read_dir(&staging_dir)
        .wrap_err_with(|| format!("Failed to read {}", staging_dir.display()))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|entry| {
            entry
                .file_type()
                .ok()
                .filter(fs::FileType::is_file)
                .map(|_| entry.path())
        })
        .collect::<Vec<_>>();
    staging_paths.sort();
    let capture_metadata = parse_game_puppet_capture_metadata(launch_output);

    let mut artifacts = Vec::new();
    let mut used_figure_numbers = BTreeSet::new();
    for staging_path in staging_paths {
        let file_name = staging_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| {
                eyre::eyre!(
                    "Screenshot filename was not valid UTF-8: {}",
                    staging_path.display()
                )
            })?;
        let metadata = capture_metadata.get(file_name).cloned().ok_or_else(|| {
            eyre::eyre!("Preview screenshot had no authoritative capture marker: {file_name}")
        })?;
        let puppet_name = metadata
            .puppet
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Capture marker omitted puppet for {file_name}"))?;
        let capture_name = metadata
            .capture
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Capture marker omitted capture for {file_name}"))?;
        let variant = metadata.variant.as_deref().ok_or_else(|| {
            eyre::eyre!("Capture marker omitted viewport variant for {file_name}")
        })?;
        if !is_safe_preview_name(puppet_name)
            || !is_safe_preview_name(capture_name)
            || !is_safe_variant_id(variant)
        {
            eyre::bail!("Preview screenshot marker was not safely namespaced: {file_name}");
        }

        let bytes = fs::read(&staging_path)
            .wrap_err_with(|| format!("Failed to read {}", staging_path.display()))?;
        let (width, height) = png_dimensions(&bytes).ok_or_else(|| {
            eyre::eyre!(
                "Preview screenshot was not a valid PNG: {}",
                staging_path.display()
            )
        })?;
        let viewport = metadata.viewport.as_ref().ok_or_else(|| {
            eyre::eyre!("Preview screenshot marker omitted viewport geometry: {file_name}")
        })?;
        let (caption_pixel_height, viewport_crop) =
            captioned_viewport_geometry(width, height, viewport)?;
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);

        let figure_number = metadata.figure_number.ok_or_else(|| {
            eyre::eyre!("Preview screenshot did not report a positive figure number: {file_name}")
        })?;
        if !used_figure_numbers.insert((
            puppet_name.to_string(),
            capture_name.to_string(),
            variant.to_string(),
            figure_number,
        )) {
            eyre::bail!(
                "Preview screenshots reported duplicate figure number {figure_number}: {file_name}"
            );
        }
        let relative_path = preview_run_relative_root
            .join(puppet_name)
            .join(variant.replace('@', "_"))
            .join(game_puppet_preview_artifact_file_name(
                figure_number,
                capture_name,
            ));
        let destination = artifact_root.join(&relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("Failed to create {}", parent.display()))?;
        }
        fs::copy(&staging_path, &destination).wrap_err_with(|| {
            format!(
                "Failed to copy preview screenshot {} to {}",
                staging_path.display(),
                destination.display()
            )
        })?;
        tracing::info!(target: ENGINE_TRACE_TARGET, preview_artifact = %destination.display(), "Game puppet preview artifact");
        artifacts.push(GamePuppetPreviewArtifact {
            puppet_name: puppet_name.to_string(),
            variant: variant.to_string(),
            capture_name: capture_name.to_string(),
            figure_number,
            relative_path,
            width,
            height,
            caption_pixel_height,
            viewport_crop,
            hash,
            metadata,
        });
    }
    if artifacts.is_empty() {
        eyre::bail!("runGameTestPreview completed without any reported screenshots");
    }
    artifacts.sort_by_key(|artifact| artifact.figure_number);

    let terminal_artifact_metadata = parse_game_puppet_terminal_artifact_metadata(launch_output)?;
    let terminal_staging_dir = working_dir.join("terminal-content");
    let mut terminal_artifacts = Vec::new();
    let mut terminal_destinations = BTreeSet::new();
    for metadata in terminal_artifact_metadata {
        if !is_safe_preview_name(&metadata.puppet_name)
            || !is_safe_preview_name(&metadata.artifact_name)
            || !is_safe_variant_id(&metadata.variant)
            || !is_safe_terminal_artifact_file_name(&metadata.file_name)
        {
            eyre::bail!(
                "Terminal artifact marker was not safely namespaced: {}",
                metadata.file_name
            );
        }
        let staging_path = terminal_staging_dir.join(&metadata.file_name);
        let bytes = fs::read(&staging_path).wrap_err_with(|| {
            format!(
                "Terminal artifact marker reported a missing or unreadable file: {}",
                staging_path.display()
            )
        })?;
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);
        let relative_path = preview_run_relative_root
            .join(&metadata.puppet_name)
            .join(metadata.variant.replace('@', "_"))
            .join(game_puppet_preview_terminal_artifact_file_name(
                &metadata.artifact_name,
                &metadata.kind,
            )?);
        if !terminal_destinations.insert(relative_path.clone()) {
            eyre::bail!(
                "Terminal artifact markers produced duplicate destination {}",
                relative_path.display()
            );
        }
        let destination = artifact_root.join(&relative_path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .wrap_err_with(|| format!("Failed to create {}", parent.display()))?;
        }
        fs::write(&destination, &bytes).wrap_err_with(|| {
            format!(
                "Failed to publish terminal artifact {} to {}",
                staging_path.display(),
                destination.display()
            )
        })?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            preview_terminal_artifact = %destination.display(),
            kind = %metadata.kind,
            "Game puppet terminal artifact"
        );
        terminal_artifacts.push(GamePuppetPreviewTerminalArtifact {
            puppet_name: metadata.puppet_name,
            variant: metadata.variant,
            artifact_name: metadata.artifact_name,
            kind: metadata.kind,
            relative_path,
            bytes: u64::try_from(bytes.len()).wrap_err("Terminal artifact exceeded u64")?,
            hash,
        });
    }
    terminal_artifacts.sort_by(|left, right| {
        (
            &left.puppet_name,
            &left.variant,
            &left.artifact_name,
            &left.kind,
        )
            .cmp(&(
                &right.puppet_name,
                &right.variant,
                &right.artifact_name,
                &right.kind,
            ))
    });

    let data_artifacts = publish_game_puppet_data_artifacts(
        launch_output,
        working_dir,
        &artifact_root,
        &preview_run_relative_root,
    )?;

    let manifest_path = artifact_root.join("preview-manifest.json");
    let manifest = render_game_puppet_preview_manifest(
        plan,
        run_options,
        &artifacts,
        &terminal_artifacts,
        &data_artifacts,
    )?;
    let run_manifest_path = preview_run_root.join("preview-manifest.json");
    fs::write(&run_manifest_path, manifest.as_bytes())
        .wrap_err_with(|| format!("Failed to write {}", run_manifest_path.display()))?;
    fs::write(&manifest_path, manifest)
        .wrap_err_with(|| format!("Failed to write {}", manifest_path.display()))?;
    let index_path = preview_run_root.join("index.html");
    fs::write(
        &index_path,
        render_game_puppet_preview_contact_sheet(&artifacts, true),
    )
    .wrap_err_with(|| format!("Failed to write {}", index_path.display()))?;
    fs::write(
        artifact_root.join("index.html"),
        render_game_puppet_preview_contact_sheet(&artifacts, false),
    )
    .wrap_err("Failed to write latest viewport contact sheet")?;
    tracing::info!(target: ENGINE_TRACE_TARGET, preview_contact_sheet = %index_path.display(), "Game puppet viewport contact sheet");
    tracing::info!(target: ENGINE_TRACE_TARGET, preview_manifest = %run_manifest_path.display(), "Durable game puppet preview manifest");
    Ok(manifest_path)
}
