use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct RepositoryBindingTaggedSurfaceJson {
    #[facet(default)]
    pub(super) working_tree_capture: Option<RawJson<'static>>,
}
