#[cfg(test)]
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
#[cfg(test)]
use crate::jar_build::engine::engine_run::ProcessSpawnReport;
#[cfg(test)]
use crate::source_projection;
use facet::Facet;
#[cfg(test)]
use std::io::Write;
#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub(crate) struct SpecialSourceLaunchReceipt {
    pub(crate) schema: String,
    pub(crate) invocation_id: String,
    pub(crate) phase: String,
    pub(crate) projection_key: String,
    pub(crate) context_identity: String,
    pub(crate) preparation_identity: String,
    pub(crate) recipe_id: String,
    pub(crate) source_lock_sha256: String,
    pub(crate) cache_identity: String,
    pub(crate) sdk_identity: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) java_trust_sha256: Option<String>,
    pub(crate) java_executable: String,
    pub(crate) tool_coordinate: String,
    pub(crate) tool_content_hash: String,
    pub(crate) main_class: String,
    pub(crate) input_coordinate: String,
    pub(crate) input_content_hash: String,
    pub(crate) input_jar: String,
    pub(crate) mapping_content_hash: String,
    pub(crate) mapping_file: String,
    pub(crate) output_jar: String,
    pub(crate) diagnostic_cwd: String,
    pub(crate) diagnostic_cwd_utf16_units: usize,
    pub(crate) launch_cwd: String,
    pub(crate) launch_cwd_utf16_units: usize,
    pub(crate) scratch_kept: bool,
    pub(crate) original_argfile: String,
    pub(crate) transport_argfile: String,
    pub(crate) argfile_bytes: usize,
    pub(crate) argfile_sha256: String,
    pub(crate) child_created: bool,
    pub(crate) child_pid: Option<u32>,
    pub(crate) io_error_kind: Option<String>,
    pub(crate) raw_os_error: Option<i32>,
    pub(crate) child_status: Option<String>,
    pub(crate) cancelled: bool,
}

impl SpecialSourceLaunchReceipt {
    #[cfg(test)]
    pub(crate) fn spawn_event(&self, report: &ProcessSpawnReport) -> Self {
        let mut receipt = self.clone();
        if report.child_pid.is_some() {
            "child_created"
        } else {
            "spawn_failed"
        }
        .clone_into(&mut receipt.phase);
        receipt.child_created = report.child_pid.is_some();
        receipt.child_pid = report.child_pid;
        receipt.io_error_kind.clone_from(&report.io_error_kind);
        receipt.raw_os_error = report.raw_os_error;
        receipt
    }

    #[cfg(test)]
    pub(crate) fn persist(&self) -> eyre::Result<PathBuf> {
        let bytes = facet_json::to_string_pretty(self)?;
        // tempfile::keep uses a direct Win32 attribute call; retain the
        // checked extended-length spelling for filesystem operations only.
        let directory =
            source_projection::checked_path::checked_directory(Path::new(&self.diagnostic_cwd))?;
        let owner = tempfile::Builder::new()
            .prefix("sfm-specialsource-launch-")
            .suffix(".json")
            .tempfile_in(&directory)?;
        // Retain even a partial receipt if a write fails; never overwrite a
        // receipt from another attempt and never replace its primary error.
        let (mut file, path) = owner.keep()?;
        file.write_all(bytes.as_bytes())?;
        file.sync_all()?;
        tracing::info!(target: ENGINE_TRACE_TARGET, receipt = %path.display(), phase = %self.phase,
            scratch = %self.launch_cwd, "specialsource_launch_receipt");
        Ok(path)
    }
}
