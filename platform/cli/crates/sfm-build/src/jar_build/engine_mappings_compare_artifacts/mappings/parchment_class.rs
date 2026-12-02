use super::parchment_method::ParchmentMethod;
use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct ParchmentClass {
    pub(super) name: String,
    #[facet(default)]
    pub(super) methods: Vec<ParchmentMethod>,
}
