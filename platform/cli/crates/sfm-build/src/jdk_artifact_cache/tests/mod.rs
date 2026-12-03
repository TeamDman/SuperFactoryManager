mod cache_path_tests;
mod fixtures;
#[cfg(target_os = "linux")]
mod linux_tar_tests;
mod verified_install_tests;
#[cfg(windows)]
mod windows_install_tests;
mod zip_acquisition_tests;
mod zip_audit_tests;

#[cfg(target_os = "linux")]
pub(super) use fixtures::fixture_paths;
#[cfg(target_os = "linux")]
pub(super) use fixtures::pin_for;
#[cfg(target_os = "linux")]
pub(super) use fixtures::sdk_tar;
#[cfg(target_os = "linux")]
pub(crate) use fixtures::sdk_tar_test_fixture;
