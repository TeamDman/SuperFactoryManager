use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GamePuppetPreviewTerminalArtifactMetadata {
    pub(super) puppet_name: String,
    pub(super) variant: String,
    pub(super) artifact_name: String,
    pub(super) file_name: String,
    pub(super) kind: String,
}

pub(super) fn parse_game_puppet_terminal_artifact_metadata(
    launch_output: &str,
) -> eyre::Result<Vec<GamePuppetPreviewTerminalArtifactMetadata>> {
    const CONTENT_MARKER: &str = "SFM_GAME_PUPPET_TERMINAL_CONTENT_WRITTEN";
    const PUSH_EVIDENCE_MARKER: &str = "SFM_GAME_PUPPET_TERMINAL_PUSH_EVIDENCE_WRITTEN";
    const PROPERTIES_EVIDENCE_MARKER: &str = "SFM_GAME_PUPPET_TERMINAL_PROPERTIES_EVIDENCE_WRITTEN";
    let mut artifacts = Vec::new();
    let mut reported_files = BTreeSet::new();
    for line in launch_output.lines() {
        let kind = if line.contains(PROPERTIES_EVIDENCE_MARKER) {
            "terminal-properties"
        } else if line.contains(PUSH_EVIDENCE_MARKER) {
            "push-evidence"
        } else if line.contains(CONTENT_MARKER) {
            "terminal-content"
        } else {
            continue;
        };
        let fields = line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect::<BTreeMap<_, _>>();
        let field = |name: &str| {
            fields
                .get(name)
                .copied()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| eyre::eyre!("Terminal artifact marker omitted {name}: {line}"))
        };
        let file_name = field("file")?.to_string();
        if !reported_files.insert(file_name.clone()) {
            eyre::bail!("Terminal artifact file was reported more than once: {file_name}");
        }
        artifacts.push(GamePuppetPreviewTerminalArtifactMetadata {
            puppet_name: field("puppet")?.to_string(),
            variant: field("variant")?.to_string(),
            artifact_name: field("artifact")?.to_string(),
            file_name,
            kind: kind.to_string(),
        });
    }
    Ok(artifacts)
}

#[cfg(test)]
mod tests {
    use super::parse_game_puppet_terminal_artifact_metadata;

    #[test]
    fn terminal_artifact_metadata_distinguishes_content_push_and_properties_evidence() {
        let metadata = parse_game_puppet_terminal_artifact_metadata(
            "SFM_GAME_PUPPET_TERMINAL_CONTENT_WRITTEN puppet=terminal_transport variant=1280x720@auto artifact=full_png file=terminal_transport__full_png.txt chars=42\n\
             SFM_GAME_PUPPET_TERMINAL_PUSH_EVIDENCE_WRITTEN puppet=terminal_transport variant=1280x720@auto artifact=full_png file=terminal_transport__full_png__push-evidence.txt chars=99\n\
             SFM_GAME_PUPPET_TERMINAL_PROPERTIES_EVIDENCE_WRITTEN puppet=terminal_transport variant=1280x720@auto artifact=full_png file=terminal_transport__full_png__terminal-properties.txt chars=199",
        )
        .expect("terminal artifact markers should parse");

        assert_eq!(metadata.len(), 3);
        assert_eq!(metadata[0].kind, "terminal-content");
        assert_eq!(metadata[0].variant, "1280x720@auto");
        assert_eq!(metadata[1].kind, "push-evidence");
        assert_eq!(metadata[2].kind, "terminal-properties");
        assert_ne!(metadata[0].file_name, metadata[1].file_name);
        assert_ne!(metadata[1].file_name, metadata[2].file_name);
    }

    #[test]
    fn duplicate_terminal_artifact_files_are_rejected() {
        let error = parse_game_puppet_terminal_artifact_metadata(
            "SFM_GAME_PUPPET_TERMINAL_CONTENT_WRITTEN puppet=p variant=1280x720@auto artifact=a file=p__a.txt\n\
             SFM_GAME_PUPPET_TERMINAL_PUSH_EVIDENCE_WRITTEN puppet=p variant=1280x720@auto artifact=a file=p__a.txt",
        )
        .expect_err("duplicate source files must not silently overwrite evidence");

        assert!(error.to_string().contains("reported more than once"));
    }
}
