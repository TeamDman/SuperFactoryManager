use super::super::dependency::rewrite_class_srg_member_constants;
use super::super::graph::zip_name_to_path;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tracing::info;

pub(super) fn patch_neogradle_anonymous_constructor_debug_names(
    context: &ExecutionContext<'_>,
    classes_dir: &Path,
) -> eyre::Result<usize> {
    let debug_name_patches: &[(&str, &[(&str, &str)])] = &[
        (
            "ca/teamdman/sfm/client/text_styling/ProgramSyntaxHighlightingHelper$1.class",
            &[("arg0", "tokenSource")],
        ),
        (
            "ca/teamdman/sfm/common/containermenu/ManagerContainerMenu$1.class",
            &[
                ("arg0", "container"),
                ("arg1", "slot"),
                ("arg2", "x"),
                ("arg3", "y"),
            ],
        ),
        (
            "ca/teamdman/sfm/common/resourcetype/FluidResourceType$1.class",
            &[("arg0", "size"), ("arg1", "capacity")],
        ),
        (
            "ca/teamdman/sfm/common/resourcetype/ForgeEnergyResourceType$1.class",
            &[("arg0", "capacity")],
        ),
        (
            "ca/teamdman/sfm/common/resourcetype/ItemResourceType$1.class",
            &[("arg0", "size")],
        ),
    ];

    let mut total_replacements = 0usize;
    for (class_name, replacements) in debug_name_patches {
        context.bail_if_cancelled()?;
        let class_path = zip_name_to_path(classes_dir, class_name);
        if !class_path.is_file() {
            continue;
        }
        let mapping = replacements
            .iter()
            .map(|(from, to)| ((*from).to_string(), (*to).to_string()))
            .collect::<BTreeMap<_, _>>();
        let bytes = fs::read(&class_path)
            .wrap_err_with(|| format!("Failed to read {}", class_path.display()))?;
        context.bail_if_cancelled()?;
        let (patched_bytes, replacement_count) =
            rewrite_class_srg_member_constants(&bytes, &mapping).wrap_err_with(|| {
                format!("Failed to patch debug names in {}", class_path.display())
            })?;
        context.bail_if_cancelled()?;
        if replacement_count == 0 {
            continue;
        }
        fs::write(&class_path, patched_bytes)
            .wrap_err_with(|| format!("Failed to write {}", class_path.display()))?;
        total_replacements += replacement_count;
    }

    if total_replacements > 0 {
        info!(target: ENGINE_TRACE_TARGET, "Patched {total_replacements} NeoGradle anonymous constructor debug names");
    }
    Ok(total_replacements)
}
