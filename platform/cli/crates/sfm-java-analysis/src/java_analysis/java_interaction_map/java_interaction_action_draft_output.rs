use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionActionDraftOutput {
    pub action_id: String,
    pub arguments: Vec<String>,
}
