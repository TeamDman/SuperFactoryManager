use super::selection_rule::SelectionRule;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VersionCase<T> {
    pub minecraft_versions: Vec<String>,
    pub rule: Box<SelectionRule<T>>,
}
