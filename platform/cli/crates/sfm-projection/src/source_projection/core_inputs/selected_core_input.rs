#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelectedCoreInput {
    pub(in crate::source_projection) redirected: bool,
    pub input: String,
    pub template: bool,
}
