use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct SelectorProposalTaggedSurfaceJson {
    pub(super) selection_rule: RawJson<'static>,
}
