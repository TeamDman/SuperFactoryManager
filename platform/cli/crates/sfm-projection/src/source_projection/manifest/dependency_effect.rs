use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct DependencyEffect {
    pub dependency_id: String,
    pub component_id: String,
}
