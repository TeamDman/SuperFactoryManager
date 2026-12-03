use super::catalog_owned_file_receipt::CatalogOwnedFileReceipt;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use eyre::ensure;

/// Borrowed selected bytes bound to the checked project and its output path.
/// This view is not constructible from a path or an independent byte vector.
#[derive(Clone, Copy, Debug)]
pub struct CatalogOwnedInput<'a> {
    pub(super) output_path: &'a str,
    pub(super) artifact: &'a ProjectedArtifact,
    pub(in crate::source_projection) receipt: &'a CatalogOwnedFileReceipt,
    pub(super) declared_template: bool,
}

impl<'a> CatalogOwnedInput<'a> {
    #[must_use]
    pub fn output_path(&self) -> &'a str {
        self.output_path
    }
    #[must_use]
    pub fn source_path(&self) -> &'a str {
        &self.artifact.source_path
    }
    #[must_use]
    pub fn source_bytes(&self) -> &'a [u8] {
        &self.artifact.source_bytes
    }
    #[must_use]
    pub fn output_bytes(&self) -> &'a [u8] {
        &self.artifact.output_bytes
    }
    #[must_use]
    pub fn output_sha256(&self) -> &str {
        &self.receipt.output_sha256
    }
    /// The selected authoring metadata flag, not an inference from byte equality.
    /// Every Java output still uses the controlled Java renderer independently.
    #[must_use]
    pub fn declared_template(&self) -> bool {
        self.declared_template
    }

    /// Require an exact-copy role, with no rendering or normalization.
    ///
    /// # Errors
    /// Rejects a template-enabled role, including unchanged rendering, or any
    /// role whose raw authored and projected bytes differ.
    pub fn require_exact_copy(&self) -> Result<&'a [u8]> {
        ensure!(
            !self.declared_template,
            "selected role input declares template rendering: {}",
            self.output_path
        );
        ensure!(
            self.artifact.source_bytes == self.artifact.output_bytes,
            "selected role input is not an exact copy: {}",
            self.output_path
        );
        Ok(&self.artifact.source_bytes)
    }
}
