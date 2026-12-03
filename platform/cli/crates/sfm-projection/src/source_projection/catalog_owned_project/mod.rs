//! Ownership of exact catalog-selected project inputs.
//!
//! Dependency interpretation is deliberately separate. Schema-2 recipe and
//! schema-4 profile callers can validate collected lock bytes before invoking
//! the same ownership check. The explicit development preparation method uses
//! the guarded sync transaction; release ownership stays check-only. No build,
//! cache, JDK or acquisition capability is returned. Historical files are never read.

mod catalog_owned_file_receipt;
mod catalog_owned_input;
mod catalog_owned_project;
mod catalog_owned_project_receipt;
mod checked_input_reader;
mod collected_catalog_project;
mod generated_source_inventory;
mod invocation_source_checks;
mod recheck_issue_declarations;
/// Test-only measurement and deterministic fixture mutation. This callback
/// returns no authority; the unchanged real recheck always runs afterwards.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod recheck_observation;
mod selected_template_mode;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod source_check_observation;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod test_fixture;
#[cfg(test)]
mod tests;

pub use super::preparation_progress::ProjectionPreparationPhase;
pub use catalog_owned_file_receipt::CatalogOwnedFileReceipt;
pub use catalog_owned_input::CatalogOwnedInput;
pub use catalog_owned_project::CatalogOwnedProject;
pub use catalog_owned_project_receipt::CatalogOwnedProjectReceipt;
pub use catalog_owned_project_receipt::RECEIPT_SCHEMA;
pub use collected_catalog_project::CollectedCatalogProject;
pub use collected_catalog_project::collect_catalog_project;
pub use collected_catalog_project::collect_catalog_project_from_metadata;
#[cfg(test)]
pub use collected_catalog_project::collect_development_invocation;
