use super::local_dependency_key::LocalDependencyKey;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

const SCHEMA: &str = "sfm:binary_neoform_manifest@1";
pub(crate) const BINARY_PIPELINE_REVISION: u32 = 1;
const MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;

/// Cached binary-first `NeoForm` compile JAR manifest stored beside `classes.jar`.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub(crate) struct BinaryNeoformManifest {
    pub schema: String,
    pub binary_pipeline_revision: u32,
    pub key: String,
    pub key_descriptor_json: String,
    pub classes_bytes: u64,
    pub classes_sha256: String,
}

impl BinaryNeoformManifest {
    /// Creates a validated manifest for a freshly produced binary-first `classes.jar`.
    ///
    /// # Errors
    /// Returns an error if the JAR is empty, exceeds the size bound, or the digest is invalid.
    pub(crate) fn new(
        key: &LocalDependencyKey,
        classes_bytes: u64,
        classes_sha256: String,
    ) -> Result<Self> {
        let manifest = Self {
            schema: SCHEMA.to_owned(),
            binary_pipeline_revision: BINARY_PIPELINE_REVISION,
            key: key.directory_name(),
            key_descriptor_json: key.descriptor_json().to_owned(),
            classes_bytes,
            classes_sha256,
        };
        manifest.validate_for_key(key)?;
        Ok(manifest)
    }

    /// Validates that this manifest matches the current schema, revision, and requested `key`.
    ///
    /// # Errors
    /// Returns an error if the manifest schema, revision, payload metadata, or producer key differs.
    pub(crate) fn validate_for_key(&self, key: &LocalDependencyKey) -> Result<()> {
        ensure!(
            self.schema == SCHEMA && self.binary_pipeline_revision == BINARY_PIPELINE_REVISION,
            "Binary NeoForm manifest schema or revision differs"
        );
        ensure!(
            self.classes_bytes > 0 && self.classes_bytes <= MAX_OUTPUT_BYTES,
            "Binary NeoForm classes.jar length {} is out of bounds",
            self.classes_bytes
        );
        validate_sha256_digest(&self.classes_sha256)?;
        if self.key == key.directory_name() && self.key_descriptor_json == key.descriptor_json() {
            return Ok(());
        }
        let producer = LocalDependencyKey::stored_producer(&self.key_descriptor_json, Some(key))?;
        ensure!(
            producer.directory == key.directory_name() && producer.matches_request,
            "Binary NeoForm manifest producer inputs differ"
        );
        Ok(())
    }
}

fn validate_sha256_digest(value: &str) -> Result<()> {
    let raw = value.strip_prefix("sha256:").unwrap_or("");
    ensure!(
        raw.len() == 64
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "Binary NeoForm manifest requires complete lowercase SHA-256"
    );
    Ok(())
}
