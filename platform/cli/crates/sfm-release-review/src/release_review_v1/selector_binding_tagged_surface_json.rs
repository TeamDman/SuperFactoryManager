use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct SelectorBindingTaggedSurfaceJson {
    pub(super) selected_proposal: RawJson<'static>,
}
