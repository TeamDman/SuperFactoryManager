use super::parchment_parameter::ParchmentParameter;
use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct ParchmentMethod {
    pub(super) name: String,
    pub(super) descriptor: String,
    #[facet(default)]
    pub(super) parameters: Vec<ParchmentParameter>,
}
