use super::artifact_plan::ArtifactPlan;
use crate::jar_build::authenticated_minecraft_inputs;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftPlan {
    #[facet(skip_unless_truthy)]
    pub(crate) version_manifest: Option<ArtifactPlan>,
    pub(crate) version_json: ArtifactPlan,
    pub(crate) client_jar_url: String,
    pub(crate) server_jar_url: String,
    pub(crate) client_mappings_url: Option<String>,
    pub(crate) server_mappings_url: Option<String>,
    pub(crate) libraries_count: usize,
    #[facet(skip_serializing, opaque)]
    pub(crate) authenticated_inputs:
        Option<authenticated_minecraft_inputs::AuthenticatedMinecraftInputs>,
}
