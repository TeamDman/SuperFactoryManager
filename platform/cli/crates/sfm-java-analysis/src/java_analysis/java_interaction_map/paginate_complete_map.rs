use super::JAVA_INTERACTION_MAP_SCHEMA;
use super::JavaInteractionClassificationOutput;
use super::JavaInteractionExceptionOutput;
use super::JavaInteractionFileOutput;
use super::JavaInteractionMapOutcome;
use super::JavaInteractionMapPageOutput;
use super::JavaInteractionMapRequest;
use super::JavaInteractionMapResult;
use super::JavaInteractionOutlinkOutput;
use super::JavaInteractionReciprocityOutput;
use super::JavaInteractionRegionOutput;
use super::complete_map::CompleteMap;
use crate::java_analysis::DefinitionDocumentIdentityOutput;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use std::collections::BTreeSet;
use std::mem::take;

fn select_page_rows(
    request: &JavaInteractionMapRequest,
    complete: &CompleteMap,
    inventory: &[JavaInteractionFileOutput],
) -> Result<(
    Vec<JavaInteractionRegionOutput>,
    Vec<JavaInteractionFileOutput>,
)> {
    let region_start = usize::try_from(request.window.region_offset)
        .map_err(|error| eyre!("interaction-map region offset does not fit usize: {error}"))?;
    let inventory_start = usize::try_from(request.window.inventory_offset)
        .map_err(|error| eyre!("interaction-map inventory offset does not fit usize: {error}"))?;
    if region_start > complete.regions.len() {
        bail!("interaction-map region offset exceeds the region count");
    }
    if inventory_start > inventory.len() {
        bail!("interaction-map inventory offset exceeds the file count");
    }
    let region_end = region_start
        .saturating_add(usize::try_from(request.window.max_regions).unwrap_or(usize::MAX))
        .min(complete.regions.len());
    let inventory_end = inventory_start
        .saturating_add(usize::try_from(request.window.max_inventory_files).unwrap_or(usize::MAX))
        .min(inventory.len());
    Ok((
        complete.regions[region_start..region_end].to_vec(),
        inventory[inventory_start..inventory_end].to_vec(),
    ))
}

fn new_page_result(
    request: &JavaInteractionMapRequest,
    semantic_generation: u64,
    semantic_fingerprint: String,
    complete: &mut CompleteMap,
    total_regions: u64,
    total_inventory_files: u64,
) -> JavaInteractionMapResult {
    JavaInteractionMapResult {
        schema: JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
        request_id: request.request_id,
        request_generation: request.request_generation,
        workspace_generation: request.workspace.workspace_generation,
        workspace_fingerprint: request.workspace.workspace_fingerprint.clone(),
        document_generation: request.request_generation,
        semantic_generation,
        semantic_fingerprint,
        outcome: JavaInteractionMapOutcome::Success,
        document: DefinitionDocumentIdentityOutput::from(&request.document),
        domains: take(&mut complete.domains),
        projections: take(&mut complete.projections),
        regions: Vec::new(),
        classifications: Vec::new(),
        outlinks: Vec::new(),
        reciprocity: Vec::new(),
        exceptions: Vec::new(),
        files: Vec::new(),
        page: JavaInteractionMapPageOutput {
            region_offset: request.window.region_offset,
            returned_regions: 0,
            total_regions,
            next_region_offset: None,
            inventory_offset: request.window.inventory_offset,
            returned_inventory_files: 0,
            total_inventory_files,
            next_inventory_offset: None,
            encoded_bytes: 0,
        },
        diagnostics: take(&mut complete.diagnostics),
    }
}

fn normalized_inventory(
    mut inventory: Vec<JavaInteractionFileOutput>,
) -> Vec<JavaInteractionFileOutput> {
    inventory.sort();
    inventory.dedup();
    inventory
}

pub(super) fn paginate_complete_map(
    request: &JavaInteractionMapRequest,
    semantic_generation: u64,
    semantic_fingerprint: String,
    mut complete: CompleteMap,
    inventory: Vec<JavaInteractionFileOutput>,
) -> Result<JavaInteractionMapResult> {
    let inventory = normalized_inventory(inventory);
    let total_regions = u64::try_from(complete.regions.len()).unwrap_or(u64::MAX);
    let total_inventory_files = u64::try_from(inventory.len()).unwrap_or(u64::MAX);
    let (mut selected_regions, mut selected_inventory) =
        select_page_rows(request, &complete, &inventory)?;
    let mut result = new_page_result(
        request,
        semantic_generation,
        semantic_fingerprint,
        &mut complete,
        total_regions,
        total_inventory_files,
    );

    install_page_relations(
        &mut result,
        &selected_regions,
        &selected_inventory,
        &complete.classifications,
        &complete.outlinks,
        &complete.reciprocity,
        &complete.exceptions,
    );
    if refresh_encoded_bytes(&mut result)? <= request.window.max_encoded_bytes {
        return Ok(result);
    }

    // Preserve at least one row from every non-empty requested lane so a
    // successful bounded page always advances both advertised cursors. The
    // current document's semantic regions are the primary payload; workspace
    // inventory is independently pageable supporting context. Trim inventory
    // first so a large workspace cannot silently punch holes in the canvas
    // interaction map. Prefix size is monotonic, so find each largest fitting
    // prefix in logarithmic serialization probes.
    if selected_inventory.len() > 1 {
        let fitting = largest_fitting_prefix(selected_inventory.len() - 1, |count| {
            install_page_relations(
                &mut result,
                &selected_regions,
                &selected_inventory[..count],
                &complete.classifications,
                &complete.outlinks,
                &complete.reciprocity,
                &complete.exceptions,
            );
            Ok(refresh_encoded_bytes(&mut result)? <= request.window.max_encoded_bytes)
        })?;
        if let Some(count) = fitting {
            selected_inventory.truncate(count);
            install_page_relations(
                &mut result,
                &selected_regions,
                &selected_inventory,
                &complete.classifications,
                &complete.outlinks,
                &complete.reciprocity,
                &complete.exceptions,
            );
            refresh_encoded_bytes(&mut result)?;
            return Ok(result);
        }
        selected_inventory.truncate(1);
    }

    if selected_regions.len() > 1 {
        let fitting = largest_fitting_prefix(selected_regions.len() - 1, |count| {
            install_page_relations(
                &mut result,
                &selected_regions[..count],
                &selected_inventory,
                &complete.classifications,
                &complete.outlinks,
                &complete.reciprocity,
                &complete.exceptions,
            );
            Ok(refresh_encoded_bytes(&mut result)? <= request.window.max_encoded_bytes)
        })?;
        if let Some(count) = fitting {
            selected_regions.truncate(count);
            install_page_relations(
                &mut result,
                &selected_regions,
                &selected_inventory,
                &complete.classifications,
                &complete.outlinks,
                &complete.reciprocity,
                &complete.exceptions,
            );
            refresh_encoded_bytes(&mut result)?;
            return Ok(result);
        }
        selected_regions.truncate(1);
    }

    install_page_relations(
        &mut result,
        &selected_regions,
        &selected_inventory,
        &complete.classifications,
        &complete.outlinks,
        &complete.reciprocity,
        &complete.exceptions,
    );
    let encoded_bytes = refresh_encoded_bytes(&mut result)?;
    if encoded_bytes > request.window.max_encoded_bytes {
        bail!(
            "Java interaction-map minimum non-empty page exceeds max_encoded_bytes={} bytes",
            request.window.max_encoded_bytes
        );
    }
    Ok(result)
}

fn largest_fitting_prefix(
    maximum: usize,
    mut fits: impl FnMut(usize) -> Result<bool>,
) -> Result<Option<usize>> {
    let mut low = 1_usize;
    let mut high = maximum;
    let mut best = None;
    while low <= high {
        let middle = low + (high - low) / 2;
        if fits(middle)? {
            best = Some(middle);
            low = middle.saturating_add(1);
        } else {
            high = middle.saturating_sub(1);
        }
    }
    Ok(best)
}

fn refresh_encoded_bytes(result: &mut JavaInteractionMapResult) -> Result<u64> {
    for _ in 0..4 {
        let encoded = facet_json::to_string(&*result)
            .map_err(|error| eyre!("failed to encode Java interaction map: {error}"))?;
        let encoded_bytes = u64::try_from(encoded.len()).unwrap_or(u64::MAX);
        if result.page.encoded_bytes == encoded_bytes {
            return Ok(encoded_bytes);
        }
        result.page.encoded_bytes = encoded_bytes;
    }
    bail!("Java interaction-map encoded size did not converge");
}

fn install_page_relations(
    result: &mut JavaInteractionMapResult,
    selected_regions: &[JavaInteractionRegionOutput],
    selected_inventory: &[JavaInteractionFileOutput],
    all_classifications: &[JavaInteractionClassificationOutput],
    all_outlinks: &[JavaInteractionOutlinkOutput],
    all_reciprocity: &[JavaInteractionReciprocityOutput],
    all_exceptions: &[JavaInteractionExceptionOutput],
) {
    let region_ids = selected_regions
        .iter()
        .map(|region| region.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut outlinks = all_outlinks
        .iter()
        .filter(|outlink| region_ids.contains(outlink.source_region_id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let selected_outlink_ids = outlinks
        .iter()
        .map(|outlink| outlink.id.as_str())
        .collect::<BTreeSet<_>>();
    let reciprocity = all_reciprocity
        .iter()
        .filter(|evidence| {
            selected_outlink_ids.contains(evidence.definition_outlink_id.as_str())
                || selected_outlink_ids.contains(evidence.reference_outlink_id.as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    let reciprocal_ids = reciprocity
        .iter()
        .flat_map(|evidence| {
            [
                evidence.definition_outlink_id.as_str(),
                evidence.reference_outlink_id.as_str(),
            ]
        })
        .collect::<BTreeSet<_>>();
    outlinks.extend(
        all_outlinks
            .iter()
            .filter(|outlink| reciprocal_ids.contains(outlink.id.as_str()))
            .cloned(),
    );
    outlinks.sort();
    outlinks.dedup();
    result.regions = selected_regions.to_vec();
    result.classifications = all_classifications
        .iter()
        .filter(|classification| region_ids.contains(classification.region_id.as_str()))
        .cloned()
        .collect();
    result.outlinks = outlinks;
    result.reciprocity = reciprocity;
    result.exceptions = all_exceptions
        .iter()
        .filter(|exception| region_ids.contains(exception.region_id.as_str()))
        .cloned()
        .collect();
    result.files = selected_inventory.to_vec();
    result.page.returned_regions = u64::try_from(result.regions.len()).unwrap_or(u64::MAX);
    result.page.next_region_offset = request_next_offset(
        result.page.region_offset,
        result.page.returned_regions,
        result.page.total_regions,
    );
    result.page.returned_inventory_files = u64::try_from(result.files.len()).unwrap_or(u64::MAX);
    result.page.next_inventory_offset = request_next_offset(
        result.page.inventory_offset,
        result.page.returned_inventory_files,
        result.page.total_inventory_files,
    );
}

fn request_next_offset(offset: u64, returned: u64, total: u64) -> Option<u64> {
    let next = offset.saturating_add(returned);
    (next < total).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::largest_fitting_prefix;

    #[test]
    fn largest_fitting_prefix_is_exact_and_logarithmic() {
        let mut probes = 0_usize;
        let selected = largest_fitting_prefix(16_383, |count| {
            probes += 1;
            Ok(count <= 3_289)
        })
        .expect("prefix search");
        assert_eq!(selected, Some(3_289));
        assert!(probes <= 15, "binary prefix search used {probes} probes");

        assert_eq!(
            largest_fitting_prefix(32, |_| Ok(false)).expect("no fitting prefix"),
            None
        );
        assert_eq!(
            largest_fitting_prefix(32, |_| Ok(true)).expect("all prefixes fit"),
            Some(32)
        );
    }
}
