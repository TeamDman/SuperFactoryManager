use super::super::JavaDependencyResolutionDefinition;
use super::super::JavaSymbolKind;
use std::borrow::Borrow;
use std::collections::BTreeSet;
use std::iter::once;

pub(super) fn relevant_resolution_definitions(
    definitions: &[JavaDependencyResolutionDefinition],
    source: &str,
) -> Vec<JavaDependencyResolutionDefinition> {
    let identifiers = java_identifier_tokens(source);
    let member_accesses = java_member_access_tokens(source);
    definitions
        .iter()
        .filter(|definition| {
            resolution_definition_is_relevant(
                definition.symbol.kind,
                &definition.symbol.owner,
                &definition.symbol.name,
                &identifiers,
                &member_accesses,
            )
        })
        .cloned()
        .collect()
}

pub(super) fn resolution_definition_is_relevant<T: Borrow<str> + Ord, U: Borrow<str> + Ord>(
    kind: JavaSymbolKind,
    owner: &str,
    name: &str,
    identifiers: &BTreeSet<T>,
    member_accesses: &BTreeSet<U>,
) -> bool {
    let owner_name = owner.rsplit(['.', '$']).next().unwrap_or(owner);
    match kind {
        JavaSymbolKind::Class
        | JavaSymbolKind::Interface
        | JavaSymbolKind::Enum
        | JavaSymbolKind::Record
        | JavaSymbolKind::Annotation => identifiers.contains(name),
        JavaSymbolKind::Constructor => identifiers.contains(owner_name),
        JavaSymbolKind::Field | JavaSymbolKind::Method => {
            member_accesses.contains(name) && identifiers.contains(owner_name)
        }
        JavaSymbolKind::LocalVariable | JavaSymbolKind::Parameter => false,
    }
}

#[must_use]
pub fn java_identifier_tokens(source: &str) -> BTreeSet<&str> {
    source
        .split(|character: char| {
            !(character == '_' || character == '$' || character.is_alphanumeric())
        })
        .filter(|token| !token.is_empty())
        .collect()
}

#[must_use]
pub fn java_member_access_tokens(source: &str) -> BTreeSet<&str> {
    let mut tokens = BTreeSet::new();
    let mut token_start = None;
    for (index, character) in source.char_indices().chain(once((source.len(), '\0'))) {
        let is_identifier = character == '_' || character == '$' || character.is_alphanumeric();
        match (token_start, is_identifier) {
            (None, true) => token_start = Some(index),
            (Some(start), false) => {
                if source[..start]
                    .chars()
                    .rev()
                    .find(|previous| !previous.is_whitespace())
                    == Some('.')
                {
                    tokens.insert(&source[start..index]);
                }
                token_start = None;
            }
            _ => {}
        }
    }
    tokens
}
