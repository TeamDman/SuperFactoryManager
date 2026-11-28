use super::target_recipe::TargetRecipe;
use facet::Facet;
#[derive(Debug, Facet)]
pub(super) struct Configuration {
    pub schema: String,
    pub targets: Vec<TargetRecipe>,
}
