use super::repository_binding_tagged_surface_json::RepositoryBindingTaggedSurfaceJson;
use facet::Facet;
use facet_json::RawJson;

#[derive(Facet)]
pub(super) struct ReleaseReviewTaggedSurfaceJson {
    pub(super) review_session: RawJson<'static>,
    pub(super) selector_bindings: Vec<RawJson<'static>>,
    pub(super) repository_bindings: Vec<RepositoryBindingTaggedSurfaceJson>,
}
