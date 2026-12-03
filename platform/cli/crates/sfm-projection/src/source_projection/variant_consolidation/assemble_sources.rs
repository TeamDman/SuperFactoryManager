use super::consolidated_source::ConsolidatedSource;
use super::consolidation_stats::ConsolidationStats;
use super::context_selector::selector;
use super::emit_text_rule::emit_text_rule;
use super::emit_text_rule::escape_opaque_text;
use super::example::Example;
use super::membership_rule::MembershipRule;
use super::prepared_source::PreparedSource;
use super::region_kind::RegionKind;
use super::reviewed_region_ownership::ReviewedRegionOwnership;
use super::selection_rule::SelectionRule;
use super::selection_rule::build_rule;
use super::source_piece::SourcePiece;
use super::validate_witnesses::MAX_WITNESSES;
use super::verify_reconstruction::verify_reconstruction;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) const MAX_REVIEWED_FEATURE_OWNERS: usize = 64;

pub(super) fn assemble_sources(
    prepared: &PreparedSource<'_>,
    decisions: &BTreeMap<String, ReviewedRegionOwnership>,
) -> Result<ConsolidatedSource> {
    let expected: BTreeSet<_> = prepared
        .report
        .regions
        .iter()
        .map(|region| region.id.as_str())
        .collect();
    ensure!(
        decisions
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            == expected,
        "source-region decisions must cover exactly the reviewed region IDs"
    );
    let first = prepared
        .ordered
        .first()
        .ok_or_else(|| eyre::eyre!("prepared source has no witnesses"))?;
    let registered_features: BTreeSet<_> = first.features.keys().cloned().collect();
    for ownership in decisions.values() {
        validate_owner_set(&ownership.allowed_features, &registered_features)?;
        for subregion in &ownership.subregions {
            validate_owner_set(&subregion.allowed_features, &registered_features)?;
        }
    }
    let membership_decision = if let Some(review) = prepared
        .report
        .regions
        .iter()
        .find(|region| matches!(region.kind, RegionKind::Membership))
    {
        let ownership = &decisions[&review.id];
        ensure!(
            ownership.subregions.is_empty(),
            "membership regions cannot be split into text ranges"
        );
        build_rule(&prepared.presence, &ownership.allowed_features)?
    } else {
        SelectionRule::Value(first.source.is_some())
    };
    let membership = MembershipRule {
        decision: membership_decision,
        witnessed_contexts: prepared
            .ordered
            .iter()
            .map(|variant| selector(variant))
            .collect(),
        registered_features,
        allow_unseen_features: prepared.statistics.present_contexts == prepared.ordered.len()
            && prepared.statistics.distinct_sources == 1,
    };
    let mut statistics = prepared.statistics.clone();
    let template = if statistics.present_contexts == 0 {
        None
    } else {
        let mut output = String::new();
        for piece in &prepared.pieces {
            match piece {
                SourcePiece::Common(text) => {
                    statistics.shared_lines += text.split_inclusive('\n').count();
                    output.push_str(&escape_opaque_text(text)?);
                }
                SourcePiece::Conditional {
                    region_id,
                    examples,
                } => {
                    emit_reviewed_region(
                        &mut output,
                        examples,
                        &decisions[region_id],
                        &mut statistics,
                    )?;
                }
            }
        }
        Some(output)
    };
    let result = ConsolidatedSource {
        template,
        membership,
        statistics,
    };
    verify_reconstruction(&result, &prepared.ordered)?;
    Ok(result)
}

fn validate_owner_set(owners: &BTreeSet<String>, registered: &BTreeSet<String>) -> Result<()> {
    ensure!(
        owners.len() <= MAX_REVIEWED_FEATURE_OWNERS && owners.is_subset(registered),
        "reviewed region contains unregistered or excessive feature owners"
    );
    Ok(())
}

fn emit_reviewed_region(
    output: &mut String,
    examples: &[Example<'_, String>],
    ownership: &ReviewedRegionOwnership,
    statistics: &mut ConsolidationStats,
) -> Result<()> {
    if ownership.subregions.is_empty() {
        return emit_examples(output, examples, &ownership.allowed_features, statistics);
    }
    ensure!(
        ownership.allowed_features.is_empty(),
        "split regions must use explicit subregion owners, not a parent catchall"
    );
    ensure!(
        ownership.subregions.len() <= MAX_WITNESSES,
        "reviewed region exceeds the bounded subregion count"
    );
    let expected_ids: BTreeSet<_> = examples
        .iter()
        .map(|example| example.variant.id.as_str())
        .collect();
    let lines: Vec<Vec<_>> = examples
        .iter()
        .map(|example| example.value.split_inclusive('\n').collect())
        .collect();
    let mut cursors = vec![0; examples.len()];
    for subregion in &ownership.subregions {
        ensure!(
            subregion
                .witness_lines
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                == expected_ids,
            "subregion ranges must name exactly every reviewed content witness"
        );
        let mut pieces = Vec::new();
        for (index, example) in examples.iter().enumerate() {
            let range = subregion.witness_lines[&example.variant.id];
            ensure!(
                range.start == cursors[index]
                    && range.start <= range.end
                    && range.end <= lines[index].len(),
                "noncontiguous, overlapping or out-of-bounds subregion range for '{}'",
                example.variant.id
            );
            pieces.push(Example {
                variant: example.variant,
                value: lines[index][range.start..range.end].concat(),
            });
            cursors[index] = range.end;
        }
        emit_examples(output, &pieces, &subregion.allowed_features, statistics)?;
    }
    ensure!(
        cursors
            .iter()
            .zip(&lines)
            .all(|(cursor, source)| *cursor == source.len()),
        "subregion partitions omit reviewed content lines"
    );
    Ok(())
}

fn emit_examples(
    output: &mut String,
    examples: &[Example<'_, String>],
    owners: &BTreeSet<String>,
    statistics: &mut ConsolidationStats,
) -> Result<()> {
    let rule = build_rule(examples, owners)?;
    if let SelectionRule::Value(text) = &rule {
        statistics.shared_lines += text.split_inclusive('\n').count();
        output.push_str(&escape_opaque_text(text)?);
    } else {
        ensure!(
            output.is_empty() || output.ends_with('\n'),
            "conditional region does not start at a whole-line boundary"
        );
        ensure!(
            examples
                .iter()
                .all(|example| example.value.is_empty() || example.value.ends_with('\n')),
            "changed trailing text without a final newline cannot be represented by whole-line directives"
        );
        emit_text_rule(&rule, output)?;
        statistics.conditional_regions += 1;
    }
    Ok(())
}
