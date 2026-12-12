use crate::jar_build::ArtifactId;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context as _;
use eyre::Result;
use flate2::Compression;
use sfm_bytecode::BytecodeRemapper;
use sfm_bytecode::ClassHierarchy;
use sfm_bytecode::JarArchive;
use sfm_bytecode::MappingFile;
use sfm_bytecode::RemapperOptions;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;
use tracing::debug;
use tracing::info_span;

/// Shared per-batch Rust bytecode remapper for `fg.deobf` Forge mod dependencies.
///
/// Built lazily on the first cache miss so warm builds pay zero mapping/hierarchy parse cost.
pub(super) struct RustDependencyRemapper {
    mapping: MappingFile,
    base_hierarchy: ClassHierarchy,
    member_mappings: BTreeMap<String, String>,
}

impl RustDependencyRemapper {
    pub(super) fn build(
        context: &ExecutionContext<'_>,
        tsrg_text: &str,
        member_mappings: BTreeMap<String, String>,
    ) -> Result<Self> {
        let _span = info_span!(
            target: ENGINE_TRACE_TARGET,
            "rust_dependency_remapper_init",
            mc = %context.plan.minecraft_version
        )
        .entered();
        let started = Instant::now();
        let mapping = MappingFile::parse_tsrg(tsrg_text)
            .wrap_err("Failed to parse srg_to_official.tsrg for Rust dependency deobfuscation")?;
        let mut base_hierarchy = ClassHierarchy::new();
        let mut hierarchy_jars = Vec::new();
        if let Ok(renamed) = context.mcp_output_path("rename/output.jar")
            && renamed.is_file()
        {
            hierarchy_jars.push(renamed);
        }
        if let Ok(universal) = context.artifact(ArtifactId::from("forge-universal"))
            && universal.cache_path.is_file()
        {
            hierarchy_jars.push(universal.cache_path.clone());
        }
        let jar_refs: Vec<&Path> = hierarchy_jars.iter().map(Path::new).collect();
        base_hierarchy
            .add_jar_paths(&jar_refs)
            .wrap_err("Failed to index base Forge class hierarchy for dependency deobfuscation")?;
        debug!(
            target: ENGINE_TRACE_TARGET,
            classes = base_hierarchy.len(),
            elapsed_ms = started.elapsed().as_millis(),
            "Initialized shared Rust dependency remapper"
        );
        Ok(Self {
            mapping,
            base_hierarchy,
            member_mappings,
        })
    }

    pub(super) fn remap_jar(&self, input: &Path, output: &Path) -> Result<()> {
        let _span = info_span!(
            target: ENGINE_TRACE_TARGET,
            "rust_dependency_remap_jar",
            input = %input.display(),
            output = %output.display(),
        )
        .entered();
        let input_archive = JarArchive::read_from_path(input)
            .wrap_err_with(|| format!("Failed to read dependency JAR {}", input.display()))?;
        let mut hierarchy = self.base_hierarchy.clone();
        hierarchy.add_archive(&input_archive).wrap_err_with(|| {
            format!(
                "Failed to index dependency class hierarchy {}",
                input.display()
            )
        })?;
        let remapper = BytecodeRemapper::new(
            &self.mapping,
            &hierarchy,
            RemapperOptions {
                fix_source_file: false,
                fix_records: false,
                strip_signatures: true,
                srg_member_constants: Some(self.member_mappings.clone()),
            },
        );
        let output_archive = remapper
            .remap_archive(&input_archive)
            .wrap_err_with(|| format!("Failed to remap dependency JAR {}", input.display()))?;
        output_archive
            .write_to_path(output, Compression::fast())
            .wrap_err_with(|| {
                format!(
                    "Failed to write remapped dependency JAR {}",
                    output.display()
                )
            })
    }
}
