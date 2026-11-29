use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub struct PreflightDocument {
    pub schema_version: u32,
}
