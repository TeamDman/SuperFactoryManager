use crate::jar_build::engine::ENGINE_TRACE_TARGET;
#[cfg(test)]
use eyre::Context as _;
use std::collections::BTreeMap;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::Path;
use tracing::debug_span;

#[cfg(test)]
pub(in crate::jar_build::engine) fn read_unique_srg_member_mappings(
    mapping_path: &Path,
) -> eyre::Result<BTreeMap<String, String>> {
    let content = fs::read_to_string(mapping_path)
        .wrap_err_with(|| format!("Failed to read {}", mapping_path.display()))?;
    Ok(parse_unique_srg_member_mappings(&content))
}

pub(in crate::jar_build::engine) fn parse_unique_srg_member_mappings(
    content: &str,
) -> BTreeMap<String, String> {
    let candidates = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "read_unique_srg_member_mappings_parse",
            bytes = content.len()
        )
        .entered();
        // Other dependency workers can wait on this invocation's lazy map.
        // Build it on the first producer's thread, without entering its pool again.
        let mut candidates = BTreeMap::new();
        for (srg, named) in content.lines().filter_map(parse_srg_member_mapping_line) {
            insert_unique_member_mapping(&mut candidates, srg, named);
        }
        candidates
    };

    candidates
        .into_iter()
        .filter_map(|(srg, named)| named.map(|named| (srg, named)))
        .collect()
}

fn parse_srg_member_mapping_line(line: &str) -> Option<(&str, &str)> {
    if !line.starts_with('\t') && !line.starts_with(' ') {
        return None;
    }
    if line.starts_with("\t\t") || line.starts_with("  ") {
        return None;
    }
    let parts = line.split_whitespace().collect::<Vec<_>>();
    match parts.as_slice() {
        [srg, named] if is_srg_member_name(srg) => Some((*srg, *named)),
        [srg, _descriptor, named] if is_srg_member_name(srg) => Some((*srg, *named)),
        _ => None,
    }
}

fn insert_unique_member_mapping(
    candidates: &mut BTreeMap<String, Option<String>>,
    srg: &str,
    named: &str,
) {
    match candidates.get_mut(srg) {
        Some(existing) if existing.as_deref() == Some(named) => {}
        Some(existing) => *existing = None,
        None => {
            candidates.insert(srg.to_string(), Some(named.to_string()));
        }
    }
}

fn is_srg_member_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("f_").or_else(|| name.strip_prefix("m_")) else {
        return false;
    };
    let Some(number) = rest.strip_suffix('_') else {
        return false;
    };
    !number.is_empty() && number.chars().all(|character| character.is_ascii_digit())
}
