use super::srg_mapping_class_section::collect_srg_mapping_class_sections;
use super::srg_mapping_class_section::render_srg_mapping_class_section;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::atomic_write_file_in_parent;
use eyre::Context as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use tracing::debug_span;
use tracing::info;
use tracing::instrument;

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(input = %srg_to_named.display(), output = %output.display())
)]
pub(in crate::jar_build::engine) fn write_srg_to_named_mapping_file(
    srg_to_named: &Path,
    output: &Path,
) -> eyre::Result<()> {
    let content = fs::read_to_string(srg_to_named)
        .wrap_err_with(|| format!("Failed to read {}", srg_to_named.display()))?;
    let sections = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "write_srg_to_named_mapping_file_collect_sections",
            bytes = content.len()
        )
        .entered();
        collect_srg_mapping_class_sections(&content)
    };
    let class_mappings = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "write_srg_to_named_mapping_file_build_class_map",
            classes = sections.len()
        )
        .entered();
        sections
            .iter()
            .map(|section| {
                (
                    section.srg_class.to_string(),
                    section.named_class.to_string(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let rendered_sections = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "write_srg_to_named_mapping_file_render",
            classes = sections.len()
        )
        .entered();
        sections
            .par_iter()
            .map(|section| render_srg_mapping_class_section(section, &class_mappings))
            .collect::<Vec<eyre::Result<_>>>()
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()?
    };
    let output_text = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "write_srg_to_named_mapping_file_merge_rendered",
            classes = rendered_sections.len()
        )
        .entered();
        rendered_sections.concat()
    };

    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "write_srg_to_named_mapping_file_write")
                .entered();
        atomic_write_file_in_parent(output, ".refmap-remap-", |file| {
            file.write_all(output_text.as_bytes())?;
            Ok(())
        })?;
    };
    info!(target: ENGINE_TRACE_TARGET, "Generated Mixin refmap remap file: {}", output.display());
    Ok(())
}

pub(super) fn remap_descriptor_classes(
    descriptor: &str,
    class_mappings: &BTreeMap<String, String>,
) -> String {
    let mut output = String::with_capacity(descriptor.len());
    let mut cursor = 0;
    while let Some(relative_start) = descriptor[cursor..].find('L') {
        let start = cursor + relative_start;
        output.push_str(&descriptor[cursor..=start]);
        let name_start = start + 1;
        let Some(relative_end) = descriptor[name_start..].find(';') else {
            cursor = name_start;
            break;
        };
        let end = name_start + relative_end;
        let class_name = &descriptor[name_start..end];
        output.push_str(
            class_mappings
                .get(class_name)
                .map_or(class_name, String::as_str),
        );
        output.push(';');
        cursor = end + 1;
    }
    output.push_str(&descriptor[cursor..]);
    output
}
