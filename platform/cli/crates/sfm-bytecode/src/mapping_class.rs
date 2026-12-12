use crate::MappingField;
use crate::MappingMethod;
use std::collections::BTreeMap;

/// Class mapping entry inside a [`crate::MappingFile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingClass {
    pub original: String,
    pub mapped: String,
    pub fields: BTreeMap<String, MappingField>,
    pub methods: BTreeMap<(String, String), MappingMethod>,
}

impl MappingClass {
    #[must_use]
    pub fn remap_field<'a>(&'a self, name: &'a str) -> &'a str {
        self.fields
            .get(name)
            .map_or(name, |field| field.mapped.as_str())
    }

    #[must_use]
    pub fn remap_method<'a>(&'a self, name: &'a str, descriptor: &str) -> &'a str {
        self.methods
            .get(&(name.to_owned(), descriptor.to_owned()))
            .map_or(name, |method| method.mapped.as_str())
    }
}
