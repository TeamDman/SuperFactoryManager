use super::JavaInteractionExceptionEffect;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionExceptionOutput {
    pub id: String,
    pub region_id: String,
    pub code: String,
    pub reason: String,
    pub effect: JavaInteractionExceptionEffect,
    pub witness: String,
}
