use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub struct Repository {
    pub name: String,
    pub url: String,
}
