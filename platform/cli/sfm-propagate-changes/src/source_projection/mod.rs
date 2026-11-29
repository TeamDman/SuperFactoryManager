pub mod catalog_release;
pub(crate) mod development_nfrt_dependencies;
pub mod nfrt_child_identity_supplement;
#[cfg(any(windows, target_os = "linux"))]
mod nfrt_file_open;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_held_producer;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_input_store;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_producer_output_receipt;
pub(crate) mod nfrt_project_owner;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod nfrt_tool_sdk;
#[cfg(test)]
mod projection_document_tests;

pub use sfm_projection::*;
