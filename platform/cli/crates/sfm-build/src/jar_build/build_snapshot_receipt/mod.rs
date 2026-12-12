//! Successful build outputs owned independently of compiler staging and live JVMs.
//!
//! Snapshots are append-only under the projection build lock. Publication
//! verifies the complete BLAKE3 inventory before atomically selecting latest.
//! Normal reuse trusts that completed tool-owned snapshot; explicit recheck
//! remains the full external-corruption audit path.

mod build_snapshot_receipt;
mod owned_paths;
#[path = "../build_snapshot_publication_request.rs"]
mod publication_request;
mod snapshot_file_io;
mod snapshot_inventory;

#[cfg(windows)]
#[path = "../build_snapshot_shared_runtime.rs"]
mod shared_runtime;
#[cfg(windows)]
#[path = "../build_snapshot_source_capture.rs"]
mod source_capture;
#[cfg(test)]
#[path = "../build_snapshot_source_owner_tests.rs"]
mod source_owner_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
use crate::cancellation::CancellationToken;
pub use build_snapshot_receipt::BuildSnapshotReceipt;
#[cfg(test)]
use eyre::Result;
#[cfg(windows)]
use owned_paths::canonical_directory;
pub(crate) use owned_paths::checked_descendant;
pub(crate) use owned_paths::ensure_owned_directory;
pub(crate) use owned_paths::relative_spelling;
#[cfg(windows)]
use owned_paths::relative_string;
pub(crate) use owned_paths::same_path_spelling;
pub(crate) use publication_request::BuildSnapshotPublicationRequest;
#[cfg(windows)]
pub(crate) use shared_runtime::SharedRuntimeSnapshot;
pub(super) use snapshot_file_io::open_read;
pub(crate) use snapshot_file_io::read_bounded;
#[cfg(all(test, windows))]
use snapshot_file_io::write_new;
#[cfg(windows)]
use snapshot_file_io::write_new_in_verified_dir;
#[cfg(windows)]
use snapshot_inventory::MAX_FILE_BYTES;
#[cfg(windows)]
use snapshot_inventory::MAX_FILES;
#[cfg(windows)]
use snapshot_inventory::ROOT_NAMES;
#[cfg(windows)]
use snapshot_inventory::add_bytes;
#[cfg(windows)]
use snapshot_inventory::add_parents;
#[cfg(windows)]
use snapshot_inventory::digest;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::Path;
