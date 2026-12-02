use facet::Facet;

pub const JAVA_INTERACTION_PROJECTION_SCHEMA: &str = "sfm.region-projection/1";

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionProjectionOutput {
    pub schema: String,
    pub id: String,
    pub from_domain_id: String,
    pub to_domain_id: String,
    pub loss: String,
    pub completeness: String,
    pub transform: String,
    pub fingerprint: String,
    pub authority: String,
}

pub(super) fn projection(
    id: &str,
    from_domain_id: &str,
    to_domain_id: &str,
    loss: &str,
    completeness: &str,
    transform: &str,
    fingerprint: &str,
) -> JavaInteractionProjectionOutput {
    JavaInteractionProjectionOutput {
        schema: JAVA_INTERACTION_PROJECTION_SCHEMA.to_owned(),
        id: id.to_owned(),
        from_domain_id: from_domain_id.to_owned(),
        to_domain_id: to_domain_id.to_owned(),
        loss: loss.to_owned(),
        completeness: completeness.to_owned(),
        transform: transform.to_owned(),
        fingerprint: fingerprint.to_owned(),
        authority: "sfm:rust_java_semantics".to_owned(),
    }
}
