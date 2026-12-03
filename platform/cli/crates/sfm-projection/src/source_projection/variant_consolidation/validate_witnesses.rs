use super::assemble_sources::MAX_REVIEWED_FEATURE_OWNERS;
use super::consolidation_options::ConsolidationOptions;
use super::context_selector::ContextSelector;
use super::context_selector::selector;
use super::source_variant::SourceVariant;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::btree_map;

pub(super) const MAX_WITNESSES: usize = 256;

const MAX_TOTAL_SOURCE_BYTES: usize = 128 * 1024 * 1024;

fn valid_feature_id(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_lowercase() || (index > 0 && (byte.is_ascii_digit() || byte == b'_'))
        })
}

pub(super) fn validate_and_order<'a>(
    variants: &'a [SourceVariant],
    options: &ConsolidationOptions,
) -> Result<Vec<&'a SourceVariant>> {
    ensure!(
        !variants.is_empty(),
        "source consolidation requires witnesses"
    );
    ensure!(
        variants.len() <= MAX_WITNESSES,
        "source consolidation exceeds the bounded witness count"
    );
    ensure!(
        variants
            .iter()
            .try_fold(0_usize, |total, variant| {
                total.checked_add(variant.source.as_ref().map_or(0, Vec::len))
            })
            .is_some_and(|total| total <= MAX_TOTAL_SOURCE_BYTES),
        "source consolidation exceeds the bounded source-byte budget"
    );
    ensure!(
        options.allowed_features.len() <= MAX_REVIEWED_FEATURE_OWNERS,
        "source consolidation exceeds the bounded feature-owner count"
    );
    let registered: BTreeSet<_> = variants[0].features.keys().cloned().collect();
    ensure!(
        registered.iter().all(|id| valid_feature_id(id)),
        "source consolidation contains an invalid feature identifier"
    );
    ensure!(
        options.allowed_features.is_subset(&registered),
        "source consolidation declares an unregistered feature owner"
    );
    let mut ids = BTreeSet::new();
    let mut by_selector = BTreeMap::<ContextSelector, &SourceVariant>::new();
    for variant in variants {
        ensure!(
            !variant.id.is_empty() && ids.insert(&variant.id),
            "source witness identifiers must be nonempty and unique"
        );
        ensure!(
            variant
                .minecraft_version
                .split('.')
                .all(|part| { !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) }),
            "source witness '{}' has an unsupported Minecraft version literal",
            variant.id
        );
        ensure!(
            variant.features.keys().cloned().collect::<BTreeSet<_>>() == registered,
            "source witness '{}' differs in registered feature keys",
            variant.id
        );
        match by_selector.entry(selector(variant)) {
            btree_map::Entry::Vacant(entry) => {
                entry.insert(variant);
            }
            btree_map::Entry::Occupied(mut entry) => {
                let existing = entry.get();
                ensure!(
                    existing.source == variant.source,
                    "conflicting sources for identical selectors: '{}' and '{}'",
                    existing.id,
                    variant.id
                );
                if variant.id < existing.id {
                    entry.insert(variant);
                }
            }
        }
    }
    Ok(by_selector.into_values().collect())
}
