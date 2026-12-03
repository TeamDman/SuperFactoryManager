use super::example::Example;
use super::region_boundary::RegionBoundary;
use super::region_kind::RegionKind;
use super::region_payload::RegionPayload;
use super::region_review::make_region_review;
use super::region_review_report::RegionReviewReport;
use super::source_piece::SourcePiece;
use super::source_variant::SourceVariant;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use gix::diff::blob;
use std::collections::BTreeMap;
use std::str::from_utf8;

pub(super) fn factor_sources<'a>(
    variants: &[&'a SourceVariant],
    distinct_sources: usize,
    report: &mut RegionReviewReport,
) -> Result<Vec<SourcePiece<'a>>> {
    let sources: Vec<&str> =
        variants
            .iter()
            .map(|variant| {
                from_utf8(variant.source.as_deref().ok_or_else(|| {
                    eyre::eyre!("source witness {} has no source bytes", variant.id)
                })?)
                .wrap_err_with(|| format!("source witness '{}' is not UTF-8", variant.id))
            })
            .collect::<Result<_>>()?;
    let lines: Vec<Vec<&str>> = sources
        .iter()
        .map(|source| source.split_inclusive('\n').collect())
        .collect();
    let base = choose_reference(&sources)?;
    let maps: Vec<_> = lines
        .iter()
        .map(|other| shared_line_map(&lines[base], other))
        .collect();
    let anchors: Vec<_> = (0..lines[base].len())
        .filter(|index| maps.iter().all(|map| map[*index].is_some()))
        .collect();
    ensure!(
        !anchors.is_empty() || distinct_sources == 1,
        "source variants have no shared line anchor; explicit API adapter review is required instead of whole-file dispatch"
    );
    let mut pieces = Vec::new();
    let mut cursors = vec![0; variants.len()];
    let mut before_anchor = None;
    for anchor in anchors {
        let ends: Vec<_> = maps
            .iter()
            .map(|map| {
                map[anchor]
                    .ok_or_else(|| eyre::eyre!("shared source anchor {anchor} has no mapped line"))
            })
            .collect::<Result<_>>()?;
        if cursors.iter().zip(&ends).any(|(start, end)| start != end) {
            collect_region(
                &mut pieces,
                variants,
                &lines,
                RegionBoundary {
                    starts: &cursors,
                    ends: &ends,
                    before_anchor,
                    after_anchor: Some(lines[base][anchor]),
                },
                report,
            )?;
        }
        push_common(&mut pieces, lines[base][anchor]);
        before_anchor = Some(lines[base][anchor]);
        for (cursor, end) in cursors.iter_mut().zip(ends) {
            *cursor = end + 1;
        }
    }
    let ends: Vec<_> = lines.iter().map(Vec::len).collect();
    if cursors.iter().zip(&ends).any(|(start, end)| start != end) {
        collect_region(
            &mut pieces,
            variants,
            &lines,
            RegionBoundary {
                starts: &cursors,
                ends: &ends,
                before_anchor,
                after_anchor: None,
            },
            report,
        )?;
    }
    Ok(pieces)
}

fn push_common(pieces: &mut Vec<SourcePiece<'_>>, text: &str) {
    if let Some(SourcePiece::Common(common)) = pieces.last_mut() {
        common.push_str(text);
    } else {
        pieces.push(SourcePiece::Common(text.to_owned()));
    }
}

fn choose_reference(sources: &[&str]) -> Result<usize> {
    let mut counts = BTreeMap::<&str, usize>::new();
    for source in sources {
        *counts.entry(source).or_default() += 1;
    }
    let chosen = counts
        .iter()
        .max_by(|(left, left_count), (right, right_count)| {
            left_count.cmp(right_count).then_with(|| right.cmp(left))
        })
        .ok_or_else(|| eyre::eyre!("cannot choose a reference without present source witnesses"))?
        .0;
    sources
        .iter()
        .position(|source| source == chosen)
        .ok_or_else(|| eyre::eyre!("chosen reference source is missing from its witnesses"))
}

fn shared_line_map(before: &[&str], after: &[&str]) -> Vec<Option<usize>> {
    let mut input = blob::InternedInput::<&str>::default();
    input.update_before(before.iter().copied());
    input.update_after(after.iter().copied());
    let diff = blob::diff_with_slider_heuristics(blob::Algorithm::Histogram, &input);
    let mut map = vec![None; before.len()];
    let mut before_cursor = 0;
    let mut after_cursor = 0;
    for hunk in diff.hunks() {
        while before_cursor < hunk.before.start as usize {
            map[before_cursor] = Some(after_cursor);
            before_cursor += 1;
            after_cursor += 1;
        }
        before_cursor = hunk.before.end as usize;
        after_cursor = hunk.after.end as usize;
    }
    while before_cursor < before.len() {
        map[before_cursor] = Some(after_cursor);
        before_cursor += 1;
        after_cursor += 1;
    }
    map
}

fn collect_region<'a>(
    pieces: &mut Vec<SourcePiece<'a>>,
    variants: &[&'a SourceVariant],
    lines: &[Vec<&str>],
    boundary: RegionBoundary<'_>,
    report: &mut RegionReviewReport,
) -> Result<()> {
    let examples: Vec<_> = variants
        .iter()
        .enumerate()
        .map(|(index, variant)| Example {
            variant,
            value: lines[index][boundary.starts[index]..boundary.ends[index]].concat(),
        })
        .collect();
    let first = examples
        .first()
        .ok_or_else(|| eyre::eyre!("content region has no witnesses"))?;
    if examples.iter().all(|example| example.value == first.value) {
        push_common(pieces, &first.value);
    } else {
        let ordinal = report
            .regions
            .iter()
            .filter(|region| matches!(region.kind, RegionKind::Content { .. }))
            .count()
            + 1;
        let review = make_region_review(
            RegionKind::Content { ordinal },
            &examples,
            |text| RegionPayload::Text(text.clone()),
            boundary.before_anchor,
            boundary.after_anchor,
            &report.input_fingerprint,
        );
        pieces.push(SourcePiece::Conditional {
            region_id: review.id.clone(),
            examples,
        });
        report.regions.push(review);
    }
    Ok(())
}
