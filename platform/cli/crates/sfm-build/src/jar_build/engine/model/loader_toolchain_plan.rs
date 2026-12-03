use super::loader_toolchain_kind::LoaderToolchainKind;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub(crate) struct LoaderToolchainPlan {
    pub(crate) kind: LoaderToolchainKind,
    pub(crate) base_coordinate: String,
    pub(crate) userdev_coordinate: String,
    pub(crate) sources_coordinate: Option<String>,
    pub(crate) universal_coordinate: Option<String>,
}
