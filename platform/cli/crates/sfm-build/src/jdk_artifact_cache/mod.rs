//! Checksum-verified local archive cache for exact JBRSDK pins.
//! Runtime selection and activation are deliberately separate from acquisition.

mod archive_identity;
mod audit_pinned_jbrsdk;
mod cache_filesystem;
#[cfg(windows)]
mod held_installed_entry;
#[cfg(windows)]
mod held_installed_tree;
mod install_receipt;
mod jdk_cache_paths;
mod jdk_home;
#[path = "../jdk_tar.rs"]
mod linux_tar;
mod verified_archive;
mod verified_pinned_jbrsdk;
mod zip_extraction;

#[cfg(all(test, target_os = "linux"))]
#[path = "../jdk_install_lifecycle_tests.rs"]
mod install_tests;
#[cfg(test)]
mod tests;

#[cfg(all(test, target_os = "linux"))]
use crate::jdk_install_control::InstallControl;
#[cfg(all(test, target_os = "linux"))]
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
pub use audit_pinned_jbrsdk::audit_pinned_jbrsdk_zip;
use install_receipt::RECEIPT_NAME;
pub(crate) use jdk_cache_paths::JdkCachePaths;
#[cfg(all(test, target_os = "linux"))]
use std::fs;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use tests::sdk_tar_test_fixture;
use verified_archive::MAX_ARCHIVE_BYTES;
pub use verified_pinned_jbrsdk::VerifiedPinnedJbrsdk;
pub use verified_pinned_jbrsdk::acquire_pinned_jbrsdk_zip;
pub(crate) use verified_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip;
#[cfg(all(test, target_os = "linux"))]
use verified_pinned_jbrsdk::acquire_with_control;
pub use verified_pinned_jbrsdk::install_verified_pinned_jbrsdk;
#[cfg(windows)]
pub(crate) use verified_pinned_jbrsdk::open_existing_pinned_jbrsdk;
use zip_extraction::MAX_EXTRACTED_BYTES;
use zip_extraction::MAX_ZIP_ENTRIES;
use zip_extraction::safe_zip_name;
