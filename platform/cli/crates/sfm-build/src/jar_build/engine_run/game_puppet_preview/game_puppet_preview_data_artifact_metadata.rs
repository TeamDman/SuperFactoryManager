use eyre::Context as _;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GamePuppetPreviewDataArtifactMetadata {
    pub(super) puppet_name: String,
    pub(super) variant: String,
    pub(super) artifact_name: String,
    pub(super) format: String,
    pub(super) file_name: String,
    pub(super) reported_bytes: u64,
}

pub(super) fn parse_game_puppet_data_artifact_metadata(
    launch_output: &str,
) -> eyre::Result<Vec<GamePuppetPreviewDataArtifactMetadata>> {
    const ARTIFACT_MARKER: &str = "SFM_GAME_PUPPET_ARTIFACT_WRITTEN";
    let mut artifacts = Vec::new();
    let mut reported_files = BTreeSet::new();
    for line in launch_output
        .lines()
        .filter(|line| line.contains(ARTIFACT_MARKER))
    {
        let fields = line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect::<BTreeMap<_, _>>();
        let field = |name: &str| {
            fields
                .get(name)
                .copied()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| eyre::eyre!("Game puppet artifact marker omitted {name}: {line}"))
        };
        let file_name = field("file")?.to_string();
        if !reported_files.insert(file_name.clone()) {
            eyre::bail!("Game puppet artifact file was reported more than once: {file_name}");
        }
        let reported_bytes = field("bytes")?.parse::<u64>().wrap_err_with(|| {
            format!("Game puppet artifact marker reported invalid bytes: {line}")
        })?;
        artifacts.push(GamePuppetPreviewDataArtifactMetadata {
            puppet_name: field("puppet")?.to_string(),
            variant: field("variant")?.to_string(),
            artifact_name: field("artifact")?.to_string(),
            format: field("format")?.to_string(),
            file_name,
            reported_bytes,
        });
    }
    Ok(artifacts)
}
