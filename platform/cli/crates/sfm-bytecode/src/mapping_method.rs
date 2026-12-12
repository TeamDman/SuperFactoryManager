use std::collections::BTreeMap;

/// Method mapping entry inside a [`crate::MappingClass`], including optional parameter names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingMethod {
    pub original: String,
    pub descriptor: String,
    pub mapped: String,
    pub is_static: bool,
    /// Parameter index -> `(original_name, mapped_name)`.
    pub parameters: BTreeMap<usize, (String, String)>,
}
