use super::JavaInteractionReciprocityStatus;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionReciprocityOutput {
    pub definition_outlink_id: String,
    pub reference_outlink_id: String,
    pub status: JavaInteractionReciprocityStatus,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub exception_code: Option<String>,
    pub witness: String,
}
