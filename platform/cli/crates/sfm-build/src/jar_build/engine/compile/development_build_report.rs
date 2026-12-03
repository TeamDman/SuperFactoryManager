use crate::jar_build::json_path::JsonPath;
use crate::source_projection::native_project_target::NativeProjectReceipt;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct DevelopmentBuildReport {
    pub(crate) schema: String,
    pub(crate) preparation: NativeProjectReceipt,
    pub(crate) java_release: u32,
    pub(crate) tool_jvm_major: u32,
    pub(crate) actual_sdk_identity: String,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) output_jar: PathBuf,
    pub(crate) compilation: String,
    pub(crate) jar_packaging: String,
    pub(crate) application_execution: String,
    pub(crate) immutable_source_lock: bool,
}
