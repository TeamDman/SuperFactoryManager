/// Field mapping entry inside a [`crate::MappingClass`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingField {
    pub original: String,
    pub mapped: String,
    pub descriptor: Option<String>,
}
