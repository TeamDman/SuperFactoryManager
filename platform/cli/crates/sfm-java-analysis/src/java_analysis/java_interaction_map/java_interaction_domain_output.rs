use facet::Facet;

pub const JAVA_INTERACTION_DOMAIN_SCHEMA: &str = "sfm.region-domain/1";

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionDomainOutput {
    pub schema: String,
    pub id: String,
    pub kind: String,
    pub dimensions: u64,
    pub coordinate_kinds: Vec<String>,
    pub authority: String,
    pub snapshot_identity: String,
}

pub(super) fn domain(
    id: &str,
    kind: &str,
    coordinate_kinds: &[&str],
    authority: &str,
    snapshot_identity: &str,
) -> JavaInteractionDomainOutput {
    JavaInteractionDomainOutput {
        schema: JAVA_INTERACTION_DOMAIN_SCHEMA.to_owned(),
        id: id.to_owned(),
        kind: kind.to_owned(),
        dimensions: u64::try_from(coordinate_kinds.len()).unwrap_or(u64::MAX),
        coordinate_kinds: coordinate_kinds
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        authority: authority.to_owned(),
        snapshot_identity: snapshot_identity.to_owned(),
    }
}
