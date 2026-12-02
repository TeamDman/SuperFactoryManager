use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct ParchmentParameter {
    pub(super) index: usize,
    pub(super) name: String,
}
