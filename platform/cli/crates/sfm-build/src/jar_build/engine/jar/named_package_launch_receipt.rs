use super::named_jar::NAMED_JAR_MAIN;
use super::named_jar::NAMED_JAR_MAX_RECEIPT_BYTES;
use super::named_jar::NAMED_JAR_TOOL_COORDINATE;
use super::named_jar::NAMED_JAR_TOOL_HASH;
use super::named_jar::named_jar_arguments;
use super::named_jar::require_named_jar_path;
use super::named_package_held_file::NamedPackageHeldFile;
use super::named_package_input_witness::NamedPackageInputWitness;
use super::specialsource_launch::specialsource_path_utf16_units;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::ProcessSpawnReport;
use crate::source_projection;
use facet::Facet;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Stable receipt fields record independent diagnostic retention, child creation and cancellation facts."
)]
pub(crate) struct NamedPackageLaunchReceipt {
    pub(crate) schema: String,
    pub(crate) mode: String,
    pub(crate) phase: String,
    pub(crate) projection_key: String,
    pub(crate) context_identity: String,
    pub(crate) preparation_identity: String,
    pub(crate) recipe_id: String,
    pub(crate) source_lock_sha256: String,
    pub(crate) sdk_identity: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) java_trust_sha256: Option<String>,
    pub(crate) cache_identity: String,
    pub(crate) classpath_entries: usize,
    pub(crate) exact_jar_arguments: Vec<String>,
    pub(crate) compilation: String,
    pub(crate) application_execution: String,
    pub(crate) runtime_compatibility: String,
    pub(crate) java_executable: String,
    pub(crate) tool_coordinate: String,
    pub(crate) tool_content_hash: String,
    pub(crate) main_class: String,
    pub(crate) inputs: Vec<NamedPackageInputWitness>,
    pub(crate) output_jar: String,
    pub(crate) output_content_hash: Option<String>,
    pub(crate) output_bytes: Option<u64>,
    pub(crate) diagnostic_cwd: String,
    pub(crate) launch_cwd: String,
    pub(crate) launch_cwd_utf16_units: usize,
    pub(crate) scratch_kept: bool,
    pub(crate) diagnostics_kept: bool,
    pub(crate) original_argfile: String,
    pub(crate) transport_argfile: String,
    pub(crate) console_log: String,
    pub(crate) argfile_bytes: usize,
    pub(crate) argfile_sha256: String,
    pub(crate) child_created: bool,
    pub(crate) child_pid: Option<u32>,
    pub(crate) io_error_kind: Option<String>,
    pub(crate) raw_os_error: Option<i32>,
    pub(crate) child_status: Option<String>,
    pub(crate) cancelled: bool,
}

impl NamedPackageLaunchReceipt {
    #[expect(
        clippy::too_many_arguments,
        reason = "Receipt retains exact ownership, held inputs and both retained diagnostic outputs."
    )]
    pub(crate) fn prepared(
        context: &ExecutionContext<'_>,
        files: &[(String, NamedPackageHeldFile)],
        diagnostic: &Path,
        scratch: &Path,
        original: &Path,
        transport: &Path,
        log: &Path,
        bytes: &[u8],
        writer_output: &Path,
    ) -> eyre::Result<Self> {
        let (project, target) = context
            .plan
            .catalog_owner()
            .ok_or_else(|| eyre::eyre!("missing catalog Jar owner"))?;
        let paths = context.selected_package_input_paths()?;
        Ok(Self {
            schema: "sfm:named_jar_specialsource_launch@1".to_owned(),
            mode: "project_jar_two_mappings_live".to_owned(),
            phase: "prepared".to_owned(),
            projection_key: project.receipt().projection_key.clone(),
            context_identity: project.receipt().context_identity.clone(),
            preparation_identity: target.cache_identity.clone(),
            recipe_id: target.receipt.dependency_profile.clone(),
            source_lock_sha256: target.receipt.lockfile_sha256.clone(),
            sdk_identity: context.plan.java.cache_identity(),
            java_trust_sha256: None,
            cache_identity: context.plan.cache_dir.display().to_string(),
            classpath_entries: files
                .iter()
                .filter(|(role, _)| role == "live_classpath")
                .count(),
            exact_jar_arguments: named_jar_arguments(
                &paths.development_jar,
                writer_output,
                &paths.reobf_mapping,
                &paths.mixin_reobf_mapping,
            )?,
            compilation: "completed_or_valid_compile_cache".to_owned(),
            application_execution: "not_performed".to_owned(),
            runtime_compatibility: "not_performed".to_owned(),
            java_executable: require_named_jar_path(&context.plan.java.executable)?.to_owned(),
            tool_coordinate: NAMED_JAR_TOOL_COORDINATE.to_owned(),
            tool_content_hash: NAMED_JAR_TOOL_HASH.to_owned(),
            main_class: NAMED_JAR_MAIN.to_owned(),
            inputs: files
                .iter()
                .map(|(role, file)| {
                    Ok(NamedPackageInputWitness {
                        role: role.clone(),
                        path: require_named_jar_path(file.path())?.to_owned(),
                        content_hash: file.content_hash().to_string(),
                        bytes: file.bytes(),
                        empty: file.bytes() == 0,
                    })
                })
                .collect::<eyre::Result<Vec<_>>>()?,
            output_jar: require_named_jar_path(writer_output)?.to_owned(),
            output_content_hash: None,
            output_bytes: None,
            diagnostic_cwd: require_named_jar_path(diagnostic)?.to_owned(),
            launch_cwd: require_named_jar_path(scratch)?.to_owned(),
            launch_cwd_utf16_units: specialsource_path_utf16_units(scratch)?,
            scratch_kept: true,
            diagnostics_kept: true,
            original_argfile: require_named_jar_path(original)?.to_owned(),
            transport_argfile: require_named_jar_path(transport)?.to_owned(),
            console_log: require_named_jar_path(log)?.to_owned(),
            argfile_bytes: bytes.len(),
            argfile_sha256: source_projection::provenance::sha256(bytes),
            child_created: false,
            child_pid: None,
            io_error_kind: None,
            raw_os_error: None,
            child_status: None,
            cancelled: false,
        })
    }
    pub(crate) fn observe(&mut self, report: &ProcessSpawnReport) {
        if report.child_pid.is_some() {
            "child_created"
        } else {
            "spawn_failed"
        }
        .clone_into(&mut self.phase);
        self.child_created = report.child_pid.is_some();
        self.child_pid = report.child_pid;
        self.io_error_kind.clone_from(&report.io_error_kind);
        self.raw_os_error = report.raw_os_error;
    }
    pub(crate) fn persist(&self) -> eyre::Result<PathBuf> {
        let directory =
            source_projection::checked_path::checked_directory(Path::new(&self.diagnostic_cwd))?;
        let encoded = facet_json::to_string_pretty(self)?;
        eyre::ensure!(
            encoded.len() <= NAMED_JAR_MAX_RECEIPT_BYTES,
            "named Jar receipt exceeds byte bound"
        );
        let owner = tempfile::Builder::new()
            .prefix("sfm-named-package-launch-")
            .suffix(".json")
            .tempfile_in(directory)?;
        let (mut file, path) = owner.keep()?;
        file.write_all(encoded.as_bytes())?;
        file.sync_all()?;
        Ok(path)
    }
    pub(crate) fn persist_secondary(&self) -> Option<eyre::Report> {
        self.persist().err().inspect(|error| {
            tracing::error!(target: ENGINE_TRACE_TARGET, phase = %self.phase, error = %error, "named_package_receipt_write_failed");
        })
    }
}
