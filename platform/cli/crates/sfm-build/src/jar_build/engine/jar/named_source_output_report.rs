use crate::jar_build::SourceOutputLayout;
use crate::jar_build::engine::NamedSourceOrigin;
use crate::jar_build::json_path::JsonPath;
use crate::source_projection;
use std::path::PathBuf;

#[derive(Debug, facet::Facet)]
pub struct NamedSourceOutputReport {
    pub(crate) schema: String,
    pub(crate) scope: String,
    pub(crate) preparation: source_projection::native_project_target::NativeProjectReceipt,
    pub(crate) dependency_origin: NamedSourceOrigin,
    #[facet(proxy = JsonPath)]
    pub(crate) sources_archive: PathBuf,
    pub(crate) source_archive_sha256: String,
    pub(crate) source_payload_sha256: String,
    pub(crate) layout: SourceOutputLayout,
    #[facet(proxy = JsonPath)]
    pub(crate) output: PathBuf,
    pub(crate) sfm_compilation: String,
    pub(crate) source_provider_admission: String,
}
