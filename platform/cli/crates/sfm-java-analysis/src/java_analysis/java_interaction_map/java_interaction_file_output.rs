use super::JavaInteractionFileState;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionFileOutput {
    pub address: String,
    pub resolver_id: String,
    pub root_id: String,
    pub root_relative_path: String,
    pub report_path: String,
    pub source_set: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub content_hash: Option<String>,
    pub state: JavaInteractionFileState,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub diagnostic: Option<String>,
}
