use super::NamedQueryV1;
use super::ReleaseReviewDocumentV1;
use super::SurfaceKindV1;
use super::UnitSurfaceCoverage;
use super::hashtag_ranges::hashtag_ranges;
use super::hashtag_ranges::hashtag_units;
use super::hashtag_ranges::normalize_hashtag;
use super::query_expression::QueryExpression;
use super::query_operator::QueryOperator;
use super::query_parser::QueryParser;
use super::query_set_operations::set_difference;
use super::query_set_operations::set_intersection;
use super::query_set_operations::set_union;
use super::surface_coverage::surface_coverage;
use super::unit_intersections::units_intersecting;
use super::unresolved_units::unresolved_units;
use crate::review_session_v2::CommentEvaluationV2;
use crate::review_session_v2::CommentV2;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) struct QueryContext<'a> {
    document: &'a ReleaseReviewDocumentV1,
    named_queries: BTreeMap<String, &'a NamedQueryV1>,
    comments: BTreeMap<String, &'a CommentV2>,
    evaluations: BTreeMap<String, CommentEvaluationV2>,
    pub(super) domain: BTreeSet<String>,
    pub(super) approved_raw: BTreeSet<String>,
    pub(super) approved_effective: BTreeSet<String>,
    pub(super) blocking: BTreeSet<String>,
    pub(super) suspended: BTreeSet<String>,
    pub(super) missing: BTreeSet<String>,
    pub(super) deferred: BTreeSet<String>,
    pub(super) unsupported: BTreeSet<String>,
    pub(super) stale_producer: BTreeSet<String>,
    pub(super) surface_coverage: Vec<UnitSurfaceCoverage>,
}

impl<'a> QueryContext<'a> {
    pub(super) fn new_unchecked(
        document: &'a ReleaseReviewDocumentV1,
        evaluations: Vec<CommentEvaluationV2>,
    ) -> Self {
        let comments = document
            .review_session
            .comments
            .iter()
            .map(|comment| (comment.id.clone(), comment))
            .collect::<BTreeMap<_, _>>();
        let evaluations = evaluations
            .into_iter()
            .map(|evaluation| (evaluation.comment_id.clone(), evaluation))
            .collect::<BTreeMap<_, _>>();
        let domain = document
            .review_units
            .iter()
            .map(|unit| unit.id.clone())
            .collect::<BTreeSet<_>>();
        let approval =
            normalize_hashtag(&document.review_session.completion_policy.approval_hashtag);
        let approved_raw = hashtag_units(document, &comments, &evaluations, &approval, false);
        let mut blocking = BTreeSet::new();
        let mut blocking_ranges = Vec::new();
        for hashtag in &document.review_session.completion_policy.blocking_hashtags {
            blocking_ranges.extend(hashtag_ranges(
                document,
                &comments,
                &evaluations,
                &normalize_hashtag(hashtag),
                false,
            ));
            blocking.extend(hashtag_units(
                document,
                &comments,
                &evaluations,
                &normalize_hashtag(hashtag),
                false,
            ));
        }
        let approval_ranges = hashtag_ranges(document, &comments, &evaluations, &approval, true);
        let resolved_approval = units_intersecting(document, &approval_ranges);
        let surface_coverage = surface_coverage(document, &approval_ranges, &blocking_ranges);
        let approved_candidate = surface_coverage
            .iter()
            .filter(|unit| unit.fully_approved())
            .map(|unit| unit.review_unit_id.clone())
            .collect();
        let approved_effective = set_difference(&approved_candidate, &blocking);
        let suspended = set_difference(
            &approved_raw,
            &set_difference(&resolved_approval, &blocking),
        );
        let missing = unresolved_units(document, &comments, &evaluations);
        let deferred = document
            .resume_state
            .deferred_unit_ids
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>();
        let unsupported = document
            .review_units
            .iter()
            .filter(|unit| unit.surface_kind == SurfaceKindV1::Unsupported)
            .map(|unit| unit.id.clone())
            .collect::<BTreeSet<_>>();
        let generations = document
            .producer_generations
            .iter()
            .map(|producer| (producer.producer_id.as_str(), producer.generation.as_str()))
            .collect::<BTreeMap<_, _>>();
        let stale_producer = document
            .review_units
            .iter()
            .filter(|unit| {
                generations.get(unit.producer_id.as_str()).copied()
                    != Some(unit.producer_generation.as_str())
            })
            .map(|unit| unit.id.clone())
            .collect::<BTreeSet<_>>();
        let named_queries = document
            .named_queries
            .iter()
            .map(|query| (query.id.to_ascii_lowercase(), query))
            .collect::<BTreeMap<_, _>>();
        Self {
            document,
            named_queries,
            comments,
            evaluations,
            domain,
            approved_raw,
            approved_effective,
            blocking,
            suspended,
            missing,
            deferred,
            unsupported,
            stale_producer,
            surface_coverage,
        }
    }
}

pub(super) fn evaluate_expression(
    context: &QueryContext<'_>,
    expression: &QueryExpression,
    effective: bool,
    query_stack: &mut Vec<String>,
) -> Result<BTreeSet<String>> {
    match expression {
        QueryExpression::Atom(value) => evaluate_atom(context, value, effective, query_stack),
        QueryExpression::Effective(child) => evaluate_expression(context, child, true, query_stack),
        QueryExpression::Binary {
            left,
            operator,
            right,
        } => {
            let left = evaluate_expression(context, left, effective, query_stack)?;
            let right = evaluate_expression(context, right, effective, query_stack)?;
            Ok(match operator {
                QueryOperator::Union => set_union(&left, &right),
                QueryOperator::Intersect => set_intersection(&left, &right),
                QueryOperator::Difference => set_difference(&left, &right),
            })
        }
    }
}

fn evaluate_atom(
    context: &QueryContext<'_>,
    value: &str,
    effective: bool,
    query_stack: &mut Vec<String>,
) -> Result<BTreeSet<String>> {
    let lower = value.to_ascii_lowercase();
    if lower.starts_with('#') {
        let hashtag = normalize_hashtag(&lower);
        let approval = normalize_hashtag(
            &context
                .document
                .review_session
                .completion_policy
                .approval_hashtag,
        );
        if hashtag == approval {
            return Ok(if effective {
                context.approved_effective.clone()
            } else {
                context.approved_raw.clone()
            });
        }
        return Ok(hashtag_units(
            context.document,
            &context.comments,
            &context.evaluations,
            &hashtag,
            effective,
        ));
    }
    let builtin = match lower.as_str() {
        "head" | "changed" | "changed-domain" => Some(context.domain.clone()),
        "approved-raw" => Some(context.approved_raw.clone()),
        "approved-effective" => Some(context.approved_effective.clone()),
        "remaining" | "uncovered" => {
            Some(set_difference(&context.domain, &context.approved_effective))
        }
        "blocking" => Some(context.blocking.clone()),
        "suspended" => Some(context.suspended.clone()),
        "missing" => Some(context.missing.clone()),
        "deferred" => Some(context.deferred.clone()),
        "unsupported" => Some(context.unsupported.clone()),
        "stale-producer" => Some(context.stale_producer.clone()),
        _ => None,
    };
    if let Some(builtin) = builtin {
        return Ok(builtin);
    }

    let lane = context
        .document
        .review_units
        .iter()
        .filter(|unit| unit.lane_id.eq_ignore_ascii_case(value))
        .map(|unit| unit.id.clone())
        .collect::<BTreeSet<_>>();
    let configured_lane = context
        .document
        .review_session
        .revision_lanes
        .iter()
        .any(|lane| lane.id.eq_ignore_ascii_case(value))
        || context
            .document
            .repository_bindings
            .iter()
            .any(|binding| binding.lane_id.eq_ignore_ascii_case(value));
    if configured_lane {
        return Ok(lane);
    }

    if let Some(named) = context.named_queries.get(&lower) {
        if query_stack.iter().any(|entry| entry == &lower) {
            return Err(eyre!(
                "named-query cycle {} -> {}",
                query_stack.join(" -> "),
                named.id
            ));
        }
        query_stack.push(lower);
        let parsed = QueryParser::parse(&named.expression)?;
        let result = evaluate_expression(context, &parsed, effective, query_stack);
        query_stack.pop();
        return result;
    }
    // Existing v1 lane/named-query meanings take precedence over additive aliases.
    if lower == "candidate" {
        return Ok(context.domain.clone());
    }
    let lanes = context
        .document
        .repository_bindings
        .iter()
        .filter(|b| b.matches_snapshot_atom(value))
        .map(|b| b.lane_id.as_str())
        .collect::<BTreeSet<_>>();
    if !lanes.is_empty() {
        return Ok(context
            .document
            .review_units
            .iter()
            .filter(|unit| lanes.contains(unit.lane_id.as_str()))
            .map(|unit| unit.id.clone())
            .collect());
    }
    Err(eyre!("unknown release-review query atom '{value}'"))
}
