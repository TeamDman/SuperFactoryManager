use super::owned_paths::canonical_directory;
use super::owned_paths::checked_descendant;
use super::owned_paths::checked_file;
use super::owned_paths::safe_label;
use super::owned_paths::safe_relative;
use super::owned_paths::same_path_spelling;
use super::snapshot_file_io::read_bounded;
use super::snapshot_file_io::read_bounded_latest;
use super::snapshot_inventory::MAX_FILE_BYTES;
use super::snapshot_inventory::MAX_FILES;
use super::snapshot_inventory::ROOT_NAMES;
use super::snapshot_inventory::allowed_output;
use super::snapshot_inventory::inventory;
use crate::jar_build::json_path::JsonOptionalPath;
use crate::jar_build::json_path::JsonPath;
use crate::jdk::ResolvedJava;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;

mod latest_receipt;
mod materialization;
mod publication;

const SCHEMA: &str = "sfm:successful_build_snapshot@1";

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct BuildSnapshotReceipt {
    pub(crate) schema: String,
    #[facet(proxy = JsonPath)]
    pub snapshot_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) minecraft_dir: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_dir: PathBuf,
    pub(crate) snapshot_id: String,
    pub(crate) minecraft_version: String,
    pub java_major: u32,
    pub sdk_identity: String,
    pub runtime_contract: String,
    #[facet(proxy = JsonPath)]
    pub(crate) java_executable: PathBuf,
    #[facet(proxy = JsonOptionalPath)]
    pub(crate) java_home: Option<PathBuf>,
    pub(crate) java_version_output: String,
    pub(crate) java_selection: String,
    pub(crate) java_pin_url: Option<String>,
    pub(crate) java_pin_sha512: Option<String>,
    pub files: BTreeMap<String, String>,
    /// Includes empty directories so adding an unrecorded directory is detected.
    pub(crate) directories: BTreeSet<String>,
}

impl BuildSnapshotReceipt {
    /// # Errors
    /// Returns an error if the snapshot receipt cannot be read or does not pass validation.
    pub fn load(receipt_path: &Path, expected_minecraft_dir: &Path) -> Result<Self> {
        let receipt = Self::load_receipt(receipt_path, expected_minecraft_dir)?;
        receipt.recheck()?;
        Ok(receipt)
    }

    // Candidate-only parse. The reuse caller performs the same complete
    // receipt and filetree recheck immediately before returning the hit.
    fn load_receipt(receipt_path: &Path, expected_minecraft_dir: &Path) -> Result<Self> {
        let raw = if receipt_path
            .file_name()
            .is_some_and(|name| name == "latest-successful-build.json")
        {
            read_bounded_latest(receipt_path, MAX_FILE_BYTES)?
        } else {
            read_bounded(receipt_path, MAX_FILE_BYTES)?
        };
        let receipt: Self = facet_json::from_slice(&raw)
            .wrap_err("cannot parse strict successful-build snapshot receipt")?;
        ensure!(
            same_path_spelling(
                &receipt.minecraft_dir,
                &canonical_directory(expected_minecraft_dir)?
            ),
            "snapshot belongs to another Minecraft projection"
        );
        receipt.validate()?;
        let path = checked_file(receipt_path)?;
        ensure!(
            same_path_spelling(&path, &receipt.receipt_path())
                || same_path_spelling(
                    &path,
                    &receipt.cache_dir.join("state/latest-successful-build.json")
                ),
            "snapshot receipt must be its owned receipt or latest-successful-build copy"
        );
        ensure!(
            raw == receipt.json_bytes()?,
            "snapshot receipt encoding changed"
        );
        Ok(receipt)
    }

    /// # Errors
    /// Returns an error if a receipt-bound input changed or cannot be checked.
    pub fn recheck(&self) -> Result<()> {
        self.validate()?;
        ensure!(
            read_bounded(&self.receipt_path(), MAX_FILE_BYTES)? == self.json_bytes()?,
            "successful-build snapshot receipt changed"
        );
        let (files, directories) = inventory(&self.snapshot_dir, true, None)?;
        ensure!(
            files == self.files,
            "successful-build snapshot file inventory changed"
        );
        ensure!(
            directories == self.directories,
            "successful-build snapshot directory inventory changed"
        );
        Ok(())
    }

    /// Cheap admission of an already published tool-owned immutable snapshot.
    /// Full content hashing remains available through `recheck` for doctor and
    /// explicit consumers. The materializer checks every selected source file
    /// while copying and verifies its new private destination separately.
    pub(super) fn managed_recheck(&self) -> Result<()> {
        self.validate()?;
        ensure!(
            read_bounded(&self.receipt_path(), MAX_FILE_BYTES)? == self.json_bytes()?,
            "successful-build snapshot receipt changed"
        );
        for root in ROOT_NAMES {
            if self.has_root(root) {
                canonical_directory(&self.snapshot_dir.join("project").join(root))?;
            }
        }
        Ok(())
    }

    pub(crate) fn receipt_path(&self) -> PathBuf {
        self.snapshot_dir.join("receipt.json")
    }

    /// # Errors
    /// Returns an error if the receipt does not identify usable class directories.
    pub fn class_directories(&self) -> Result<Vec<PathBuf>> {
        self.recheck()?;
        Ok(["classes", "gametest/classes"]
            .into_iter()
            .filter(|root| self.directories.contains(&format!("project/{root}")))
            .map(|root| self.snapshot_dir.join("project").join(root))
            .collect())
    }

    pub(crate) fn has_root(&self, name: &str) -> bool {
        ROOT_NAMES.contains(&name) && self.directories.contains(&format!("project/{name}"))
    }

    #[must_use]
    pub fn java(&self) -> ResolvedJava {
        ResolvedJava {
            executable: self.java_executable.clone(),
            home: self.java_home.clone(),
            version_output: self.java_version_output.clone(),
            major_version: self.java_major,
            selection: self.java_selection.clone(),
            pin_url: self.java_pin_url.clone(),
            pin_sha512: self.java_pin_sha512.clone(),
        }
    }

    pub(super) fn json_bytes(&self) -> Result<Vec<u8>> {
        let mut raw = facet_json::to_string_pretty(self)?.into_bytes();
        raw.push(b'\n');
        ensure!(
            u64::try_from(raw.len())? <= MAX_FILE_BYTES,
            "snapshot receipt exceeds byte limit"
        );
        Ok(raw)
    }

    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            self.schema == SCHEMA,
            "unsupported successful-build snapshot schema"
        );
        ensure!(
            canonical_directory(&self.minecraft_dir)? == self.minecraft_dir
                && canonical_directory(&self.cache_dir)? == self.cache_dir
                && !checked_descendant(&self.minecraft_dir, &self.cache_dir)?
                    .as_os_str()
                    .is_empty(),
            "snapshot cache is outside its canonical Minecraft projection"
        );
        ensure!(
            self.snapshot_id.starts_with("snapshot-")
                && self.snapshot_id.len() > 9
                && safe_label(&self.snapshot_id),
            "invalid build snapshot ID"
        );
        safe_relative(&self.snapshot_id)?;
        ensure!(
            same_path_spelling(
                &self.snapshot_dir,
                &self
                    .cache_dir
                    .join("build-snapshots")
                    .join(&self.snapshot_id),
            ) && canonical_directory(&self.snapshot_dir)? == self.snapshot_dir,
            "snapshot directory is outside its canonical build-snapshot owner"
        );
        ensure!(
            safe_label(&self.minecraft_version)
                && self.java_major > 0
                && self.java_executable.is_absolute()
                && self
                    .java_home
                    .as_ref()
                    .is_none_or(|home| home.is_absolute())
                && !self.sdk_identity.is_empty()
                && self.sdk_identity.len() <= 1024
                && !self.runtime_contract.is_empty()
                && self.runtime_contract.len() <= 4 * 1024 * 1024,
            "snapshot runtime identity is invalid"
        );
        ensure!(
            !self.files.is_empty()
                && self.files.len() < MAX_FILES
                && self.directories.len() <= MAX_FILES,
            "snapshot inventory exceeds entry limit or is empty"
        );
        ensure!(
            self.files
                .keys()
                .any(|path| path.starts_with("project/classes/")
                    && Path::new(path).extension() == Some(OsStr::new("class"))),
            "successful snapshot requires main classes"
        );
        for (path, hash) in &self.files {
            safe_relative(path)?;
            ensure!(
                allowed_output(path, false),
                "unsupported snapshot output: {path}"
            );
            ensure!(
                hash.len() == 64
                    && hash
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()),
                "invalid snapshot BLAKE3 digest"
            );
        }
        for path in &self.directories {
            safe_relative(path)?;
            ensure!(
                allowed_output(path, true),
                "unsupported snapshot directory: {path}"
            );
        }
        Ok(())
    }
}
