use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub(crate) struct NamedPackageInputWitness {
    pub(crate) role: String,
    pub(crate) path: String,
    pub(crate) content_hash: String,
    pub(crate) bytes: u64,
    pub(crate) empty: bool,
}
