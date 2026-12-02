use super::game_puppet_preview_artifact::GamePuppetPreviewArtifact;
use super::game_puppet_preview_capture_profile::GamePuppetPreviewCaptureProfile;
use super::game_puppet_preview_data_artifact::GamePuppetPreviewDataArtifact;
use super::game_puppet_preview_manifest_capture::GamePuppetPreviewManifestCapture;
use super::game_puppet_preview_source_identity::game_puppet_preview_source_identity;
use super::game_puppet_preview_terminal_artifact::GamePuppetPreviewTerminalArtifact;
use crate::jar_build::RunOptions;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::GamePuppetPreviewManifestArtifact;
use crate::jar_build::engine::GamePuppetPreviewManifestTerminalArtifact;
use crate::jar_build::engine::GamePuppetPreviewSourceIdentity;
use crate::jar_build::engine::GamePuppetPreviewViewport;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct GamePuppetPreviewManifest {
    pub(crate) branch: String,
    #[facet(default)]
    pub projection: Option<String>,
    #[facet(rename = "minecraftVersion")]
    pub minecraft_version: String,
    #[facet(rename = "puppetSelection")]
    pub puppet_selection: String,
    #[facet(rename = "gameTest")]
    pub game_test: Option<String>,
    #[facet(rename = "sourceIdentity")]
    #[facet(default)]
    pub(crate) source_identity: Option<GamePuppetPreviewSourceIdentity>,
    /// Initial launch request, not the observed dimensions of every matrix capture.
    pub(crate) viewport: GamePuppetPreviewViewport,
    #[facet(rename = "viewportRole")]
    #[facet(default)]
    pub(crate) viewport_role: String,
    #[facet(rename = "viewportSelection")]
    #[facet(default)]
    pub(crate) viewport_selection: String,
    #[facet(rename = "captureProfile")]
    pub capture_profile: GamePuppetPreviewCaptureProfile,
    pub captures: Vec<GamePuppetPreviewManifestCapture>,
    #[facet(rename = "terminalArtifacts")]
    #[facet(default)]
    pub(crate) terminal_artifacts: Vec<GamePuppetPreviewManifestTerminalArtifact>,
    #[facet(default)]
    pub(crate) artifacts: Vec<GamePuppetPreviewManifestArtifact>,
}

pub(super) fn render_game_puppet_preview_manifest(
    plan: &BuildPlan,
    run_options: &RunOptions,
    artifacts: &[GamePuppetPreviewArtifact],
    terminal_artifacts: &[GamePuppetPreviewTerminalArtifact],
    data_artifacts: &[GamePuppetPreviewDataArtifact],
) -> eyre::Result<String> {
    plan.recheck_named_inputs()?;
    let manifest = GamePuppetPreviewManifest {
        branch: plan
            .identity
            .legacy_branch()
            .map_or_else(String::new, |branch| branch.as_str().to_owned()),
        projection: plan
            .identity
            .is_catalog_owned()
            .then(|| plan.target_label()),
        minecraft_version: plan.minecraft_version.as_ref().to_string(),
        puppet_selection: run_options.game_puppet_filter.clone().unwrap_or_default(),
        game_test: run_options.game_puppet_game_test.clone(),
        source_identity: Some(game_puppet_preview_source_identity(plan)?),
        viewport: GamePuppetPreviewViewport {
            width: run_options.preview_width,
            height: run_options.preview_height,
        },
        viewport_role: "initial-launch-window".to_string(),
        viewport_selection: run_options.game_puppet_viewport_selection.clone(),
        capture_profile: GamePuppetPreviewCaptureProfile {
            native_main_render_target: false,
            composition: "captioned-native-main-render-target".to_string(),
            hide_hud: true,
            clear_transient_overlays: false,
        },
        captures: artifacts
            .iter()
            .map(|artifact| GamePuppetPreviewManifestCapture {
                puppet: artifact.puppet_name.clone(),
                figure: artifact.figure_number,
                capture: artifact.capture_name.clone(),
                variant: artifact.variant.clone(),
                viewport: artifact.metadata.viewport.clone(),
                path: artifact.relative_path.to_string_lossy().replace('\\', "/"),
                width: artifact.width,
                height: artifact.height,
                caption_pixel_height: artifact.caption_pixel_height,
                viewport_crop: Some(artifact.viewport_crop.clone()),
                hash: artifact.hash,
                camera: artifact.metadata.camera.clone(),
                screen: artifact.metadata.screen.clone(),
                hud_hidden: artifact.metadata.hud_hidden,
            })
            .collect(),
        terminal_artifacts: terminal_artifacts
            .iter()
            .map(|artifact| GamePuppetPreviewManifestTerminalArtifact {
                puppet: artifact.puppet_name.clone(),
                artifact: artifact.artifact_name.clone(),
                variant: artifact.variant.clone(),
                kind: artifact.kind.clone(),
                path: artifact.relative_path.to_string_lossy().replace('\\', "/"),
                bytes: artifact.bytes,
                hash: artifact.hash,
            })
            .collect(),
        artifacts: data_artifacts
            .iter()
            .map(|artifact| GamePuppetPreviewManifestArtifact {
                puppet: artifact.puppet_name.clone(),
                artifact: artifact.artifact_name.clone(),
                variant: artifact.variant.clone(),
                format: artifact.format.clone(),
                content_type: artifact.content_type.clone(),
                path: artifact.relative_path.to_string_lossy().replace('\\', "/"),
                bytes: artifact.bytes,
                hash: artifact.hash,
            })
            .collect(),
    };
    Ok(facet_json::to_string_pretty(&manifest)?)
}

#[cfg(test)]
mod tests {
    use super::super::game_puppet_preview_capture_profile::GamePuppetPreviewCaptureProfile;
    use super::super::game_puppet_preview_manifest_capture::GamePuppetPreviewManifestCapture;
    use super::super::game_puppet_preview_viewport_crop::GamePuppetPreviewViewportCrop;
    use super::GamePuppetPreviewManifest;
    use crate::jar_build::engine::GamePuppetPreviewManifestArtifact;
    use crate::jar_build::engine::GamePuppetPreviewManifestTerminalArtifact;
    use crate::jar_build::engine::GamePuppetPreviewSourceIdentity;
    use crate::jar_build::engine::GamePuppetPreviewViewport;
    use crate::jar_build::hash::ContentHash;
    use crate::jar_build::hash::ContentHashAlgorithm;

    #[test]
    fn preview_manifest_uses_facet_json_with_the_stable_external_field_names() {
        let hash = ContentHash::from_bytes(b"preview", ContentHashAlgorithm::Blake3);
        let manifest = GamePuppetPreviewManifest {
            branch: "1.19.2".to_string(),
            projection: None,
            minecraft_version: "1.19.2".to_string(),
            puppet_selection: "move_1_stack_direct_walkthrough".to_string(),
            game_test: None,
            source_identity: Some(GamePuppetPreviewSourceIdentity {
                git_revision: "0123456789abcdef".to_string(),
                working_tree_dirty: true,
                source_fingerprint: hash,
            }),
            viewport: GamePuppetPreviewViewport {
                width: 1280,
                height: 720,
            },
            viewport_role: "initial-launch-window".to_string(),
            viewport_selection: "preferred".to_string(),
            capture_profile: GamePuppetPreviewCaptureProfile {
                native_main_render_target: false,
                composition: "captioned-native-main-render-target".to_string(),
                hide_hud: true,
                clear_transient_overlays: false,
            },
            captures: vec![GamePuppetPreviewManifestCapture {
                puppet: "move_1_stack_direct_walkthrough".to_string(),
                figure: 1,
                capture: "overview-00".to_string(),
                variant: "1280x720@auto".to_string(),
                viewport: None,
                path: "move_1_stack_direct_walkthrough/figure_01_overview-00.png".to_string(),
                width: 1280,
                height: 807,
                caption_pixel_height: 87,
                viewport_crop: Some(GamePuppetPreviewViewportCrop {
                    x: 0,
                    y: 87,
                    width: 1280,
                    height: 720,
                }),
                hash,
                camera: None,
                screen: Some("SFM \"editor\"".to_string()),
                hud_hidden: Some(true),
            }],
            terminal_artifacts: vec![GamePuppetPreviewManifestTerminalArtifact {
                puppet: "move_1_stack_direct_walkthrough".to_string(),
                artifact: "full_png".to_string(),
                variant: "1280x720@auto".to_string(),
                kind: "terminal-content".to_string(),
                path: "runs/example/terminal_full_png.txt".to_string(),
                bytes: 42,
                hash,
            }],
            artifacts: vec![GamePuppetPreviewManifestArtifact {
                puppet: "move_1_stack_direct_walkthrough".to_string(),
                artifact: "query-counts".to_string(),
                variant: "1280x720@auto".to_string(),
                format: "json".to_string(),
                content_type: "application/json".to_string(),
                path: "runs/example/artifact_query-counts.json".to_string(),
                bytes: 24,
                hash,
            }],
        };

        let json =
            facet_json::to_string_pretty(&manifest).expect("preview manifest should serialize");
        assert!(json.contains("\"minecraftVersion\": \"1.19.2\""));
        assert!(json.contains("\"puppetSelection\": \"move_1_stack_direct_walkthrough\""));
        assert!(json.contains("\"gitRevision\": \"0123456789abcdef\""));
        assert!(json.contains("\"workingTreeDirty\": true"));
        assert!(json.contains("\"sourceFingerprint\""));
        assert!(json.contains("\"viewportRole\": \"initial-launch-window\""));
        assert!(json.contains("\"nativeMainRenderTarget\": false"));
        assert!(json.contains("\"composition\": \"captioned-native-main-render-target\""));
        assert!(json.contains("\"captionPixelHeight\": 87"));
        assert!(json.contains("\"viewportCrop\""));
        assert!(json.contains("\"hudHidden\": true"));
        assert!(json.contains("\"clearTransientOverlays\": false"));
        assert!(json.contains(&format!("\"hash\": \"{hash}\"")));
        assert!(json.contains("\"screen\": \"SFM \\\"editor\\\"\""));
        assert!(json.contains("\"terminalArtifacts\""));
        assert!(json.contains("\"kind\": \"terminal-content\""));
        assert!(json.contains("\"artifacts\""));
        assert!(json.contains("\"contentType\": \"application/json\""));
        assert!(json.contains("\"artifact\": \"query-counts\""));
        assert!(!json.contains("minecraft_version"));
    }
}
