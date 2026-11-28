use super::provision_artifact::ProvisionArtifact;
use facet::Facet;
#[derive(Debug, Facet)]
pub(super) struct ProvisionReceipt {
    pub schema: String,
    pub artifacts: Vec<ProvisionArtifact>,
}
