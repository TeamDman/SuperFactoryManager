use super::lookup_type_declaration::LookupTypeDeclaration;
use super::type_declaration::TypeDeclaration;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub(super) struct TypeLookup {
    pub(super) by_name: BTreeMap<String, Vec<usize>>,
    visibility: BTreeMap<String, BTreeSet<String>>,
    pub(super) types: Vec<LookupTypeDeclaration>,
}

impl TypeLookup {
    pub(super) fn new(types: &[TypeDeclaration], visibility: BTreeSet<(String, String)>) -> Self {
        let mut by_name = BTreeMap::<String, Vec<usize>>::new();
        for (index, declaration) in types.iter().enumerate() {
            let qualified = &declaration.symbol().qualified_name;
            by_name.entry(qualified.clone()).or_default().push(index);
            if qualified.contains('$') {
                by_name
                    .entry(qualified.replace('$', "."))
                    .or_default()
                    .push(index);
            }
        }
        for indices in by_name.values_mut() {
            indices.sort_unstable();
            indices.dedup();
        }
        let mut visibility_by_source = BTreeMap::<String, BTreeSet<String>>::new();
        for (from, to) in visibility {
            visibility_by_source.entry(from).or_default().insert(to);
        }
        Self {
            by_name,
            visibility: visibility_by_source,
            types: types
                .iter()
                .map(|declaration| LookupTypeDeclaration {
                    qualified_name: declaration.symbol().qualified_name.clone(),
                    source_set: declaration.source_set().to_owned(),
                })
                .collect(),
        }
    }

    pub(super) fn is_visible(&self, from: &str, to: &str) -> bool {
        from == to
            || self
                .visibility
                .get(from)
                .is_some_and(|targets| targets.contains(to))
    }

    pub(super) fn visible_indices(&self, qualified_name: &str, from: &str) -> Vec<usize> {
        self.by_name
            .get(qualified_name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|index| self.is_visible(from, &self.types[*index].source_set))
            .collect()
    }

    pub(super) fn all_indices(&self, qualified_name: &str) -> Vec<usize> {
        self.by_name
            .get(qualified_name)
            .cloned()
            .unwrap_or_default()
    }
}
