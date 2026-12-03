use super::java_imports::JavaImports;
use super::java_imports::find_imports;
use super::java_imports::find_package_name;
use super::java_source_type_collector::JavaSourceTypeCollector;
use super::java_type_arguments::split_java_type_arguments;
use super::java_type_arguments::split_parameterized_type;
use super::java_type_name::is_primitive_or_void;
use super::java_type_name::qualify_java_name;
use super::method_return_draft::MethodReturnDraft;
use arborium_java::language as java_language;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use tree_sitter_patched_arborium::Parser;

/// A conservative index of return types declared in SFM Java sources.
///
/// The audit builds this before walking calls so a chained invocation such as
/// `SyntaxHelper.projectCanvasDocument(...).text()` can be resolved to the source-declared
/// return type instead of being confused with an unrelated API method named `text`.
#[derive(Clone, Debug, Default)]
pub struct JavaSourceTypeIndex {
    method_returns: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
}

impl JavaSourceTypeIndex {
    /// # Errors
    ///
    /// Returns an error when the Arborium Java grammar cannot be loaded.
    pub fn build<'a>(sources: impl IntoIterator<Item = &'a str>) -> eyre::Result<Self> {
        let mut parser = Parser::new();
        let language = java_language().into();
        parser
            .set_language(&language)
            .map_err(|error| eyre::eyre!("Failed to load Arborium Java grammar: {error}"))?;

        let mut type_owners = BTreeSet::new();
        let mut method_drafts = Vec::new();
        for source in sources {
            let Some(tree) = parser.parse(source, None) else {
                continue;
            };
            let package_name = find_package_name(tree.root_node(), source).unwrap_or_default();
            let imports = find_imports(tree.root_node(), source);
            JavaSourceTypeCollector {
                source,
                package_name: &package_name,
                imports: &imports,
                type_owners: &mut type_owners,
                method_drafts: &mut method_drafts,
                owner_stack: Vec::new(),
            }
            .visit(tree.root_node());
        }

        let mut index = Self::default();
        for draft in method_drafts {
            let Some(return_type) = resolve_indexed_type_name(&draft, &type_owners) else {
                continue;
            };
            index
                .method_returns
                .entry(draft.owner)
                .or_default()
                .entry(draft.member)
                .or_default()
                .insert(return_type);
        }
        Ok(index)
    }

    pub(super) fn method_return_type(&self, owner: &str, member: &str) -> Option<String> {
        let return_types = self.method_returns.get(owner)?.get(member)?;
        (return_types.len() == 1)
            .then(|| return_types.iter().next().cloned())
            .flatten()
    }
}

fn resolve_indexed_type_name(
    draft: &MethodReturnDraft,
    type_owners: &BTreeSet<String>,
) -> Option<String> {
    resolve_indexed_type_name_raw(
        &draft.raw_return_type,
        &draft.owner,
        &draft.package_name,
        &draft.imports,
        type_owners,
    )
}

fn resolve_indexed_type_name_raw(
    raw_type: &str,
    owner: &str,
    package_name: &str,
    imports: &JavaImports,
    type_owners: &BTreeSet<String>,
) -> Option<String> {
    let (raw_base_type, raw_type_arguments) = split_parameterized_type(raw_type.trim());
    let simple_name = raw_base_type.trim_end_matches("[]").trim();
    if simple_name.is_empty() {
        return None;
    }
    let resolved_base_type = if is_primitive_or_void(simple_name) {
        simple_name.to_owned()
    } else if simple_name == "String" {
        "java.lang.String".to_owned()
    } else if let Some(imported) = imports.direct.get(simple_name) {
        imported.clone()
    } else if simple_name.contains('.') {
        simple_name.to_owned()
    } else {
        let mut enclosing_owner = Some(owner);
        let mut resolved_nested_type = None;
        while let Some(current_owner) = enclosing_owner {
            let nested_candidate = format!("{current_owner}${simple_name}");
            if type_owners.contains(&nested_candidate) {
                resolved_nested_type = Some(nested_candidate);
                break;
            }
            enclosing_owner = current_owner.rsplit_once('$').map(|(parent, _)| parent);
        }
        resolved_nested_type.or_else(|| {
            let package_candidate = qualify_java_name(package_name, simple_name);
            type_owners
                .contains(&package_candidate)
                .then_some(package_candidate)
        })?
    };

    let Some(raw_type_arguments) = raw_type_arguments else {
        return Some(resolved_base_type);
    };
    let resolved_type_arguments = split_java_type_arguments(raw_type_arguments)
        .into_iter()
        .map(|argument| {
            resolve_indexed_type_name_raw(argument, owner, package_name, imports, type_owners)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(format!(
        "{resolved_base_type}<{}>",
        resolved_type_arguments.join(", ")
    ))
}
