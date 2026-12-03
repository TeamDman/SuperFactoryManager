use super::input_type::InputType;
use facet::Facet;

#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
pub(super) struct WireInput<'a> {
    pub(super) version: facet_json::RawJson<'a>,
    #[facet(rename = "type")]
    pub(super) kind: InputType,
    pub(super) id: facet_json::RawJson<'a>,
    #[facet(default)]
    pub(super) u: Option<facet_json::RawJson<'a>>,
    #[facet(default)]
    pub(super) v: Option<facet_json::RawJson<'a>>,
}
