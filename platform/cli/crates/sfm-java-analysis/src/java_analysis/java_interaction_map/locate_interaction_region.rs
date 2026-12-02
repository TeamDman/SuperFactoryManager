use super::JavaInteractionRegionOutput;

pub(super) fn containing_region_id(
    target: &JavaInteractionRegionOutput,
    regions: &[JavaInteractionRegionOutput],
) -> Option<String> {
    regions
        .iter()
        .filter(|candidate| {
            candidate.id != target.id
                && candidate.start_byte() <= target.start_byte()
                && target.end_byte() <= candidate.end_byte()
                && (candidate.start_byte() < target.start_byte()
                    || target.end_byte() < candidate.end_byte())
        })
        .min_by_key(|candidate| {
            (
                candidate.end_byte().saturating_sub(candidate.start_byte()),
                candidate.id.as_str(),
            )
        })
        .map(|region| region.id.clone())
}

pub(super) fn region_text<'source>(
    source: &'source str,
    region: &JavaInteractionRegionOutput,
) -> Option<&'source str> {
    let start = usize::try_from(region.start_byte()).ok()?;
    let end = usize::try_from(region.end_byte()).ok()?;
    source.get(start..end)
}
