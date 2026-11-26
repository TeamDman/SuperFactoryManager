//! Source-independent identity for the admitted dependency transformation.
//! Input acquisition/admission remains separate; parsed JSON grants no authority.

use std::env;
#[path = "local_dependency_descriptor.rs"]
mod local_dependency_descriptor;

use super::nfrt_launch_contract::NamedNfrtInvocationInput;
use super::nfrt_launch_contract::PreparedNfrtInvocationInput;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::ensure;
use local_dependency_descriptor::LocalDependencyDescriptor;

const DESCRIPTOR_SCHEMA: &str = "sfm:local_dependency_descriptor@2";
// Bump when the host or child tool changes the bytes produced for the same pinned recipe.
const PRODUCER_FORMAT_REVISION: u32 = 1;
const MAX_DESCRIPTOR_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct LocalDependencyKey {
    descriptor: LocalDependencyDescriptor,
    descriptor_json: String,
    digest: String,
    producer_sdk_sha256: String,
}

impl LocalDependencyKey {
    pub(super) fn from_prepared(
        prepared: &PreparedNfrtInvocationInput,
        sdk_identity: &str,
        full_sdk_identity: &str,
        access_transformer: Option<&[u8]>,
    ) -> Result<Self> {
        Self::from_receipt(
            prepared.receipt().clone(),
            sdk_identity,
            full_sdk_identity,
            access_transformer,
        )
    }

    fn from_receipt(
        mut receipt: NamedNfrtInvocationInput,
        sdk_identity: &str,
        full_sdk_identity: &str,
        access_transformer: Option<&[u8]>,
    ) -> Result<Self> {
        ensure!(
            access_transformer.is_none_or(|bytes| bytes.len() <= 128 * 1024),
            "Local dependency access transformer exceeds its bound"
        );
        clear_owner_labels(&mut receipt);
        Self::validate_recipe(&receipt)?;
        let producer_sdk_sha256 = sha256(facet_json::to_string(&receipt.tool_sdk)?.as_bytes());
        let descriptor = LocalDependencyDescriptor {
            schema: DESCRIPTOR_SCHEMA.to_owned(),
            producer_format_revision: PRODUCER_FORMAT_REVISION,
            os: env::consts::OS.to_owned(),
            arch: env::consts::ARCH.to_owned(),
            sdk_identity: canonical_sha256(sdk_identity)?,
            sdk_image_identity: canonical_sha256(full_sdk_identity)?,
            access_transformer_sha256: access_transformer.map(sha256),
            recipe: receipt,
        };
        let descriptor_json = facet_json::to_string(&descriptor)?;
        ensure!(
            descriptor_json.len() <= MAX_DESCRIPTOR_BYTES,
            "Oversized local dependency key"
        );
        let digest = sha256(descriptor_json.as_bytes())
            .trim_start_matches("sha256:")
            .to_owned();
        Ok(Self {
            descriptor,
            descriptor_json,
            digest,
            producer_sdk_sha256,
        })
    }

    pub(super) fn digest(&self) -> String {
        self.digest.clone()
    }

    pub(super) fn descriptor_json(&self) -> &str {
        &self.descriptor_json
    }

    pub(super) fn matches_prepared(&self, prepared: &PreparedNfrtInvocationInput) -> Result<()> {
        let mut current = prepared.receipt().clone();
        clear_owner_labels(&mut current);
        ensure!(
            self.descriptor.recipe == current,
            "Local dependency key differs from the current admitted input recipe"
        );
        Ok(())
    }

    /// Read the producer binding of an existing cache entry without reconstructing its toolchain.
    pub(super) fn stored_recipe_binding(raw: &str) -> Result<(String, String, String)> {
        ensure!(
            raw.len() <= MAX_DESCRIPTOR_BYTES,
            "Oversized historical dependency descriptor"
        );
        // Version 1 stored the platform, tool identities and recipe as nested tuples.
        let recipe = if raw.starts_with('[') {
            type LegacyDescriptor = (
                (String, String, String),
                (String, String, String),
                (Option<String>, NamedNfrtInvocationInput),
            );
            let ((schema, _, _), _, (_, recipe)): LegacyDescriptor = facet_json::from_str(raw)?;
            ensure!(
                schema == "sfm:local_dependency_descriptor@1",
                "Unknown historical dependency descriptor"
            );
            recipe
        } else {
            let descriptor: LocalDependencyDescriptor = facet_json::from_str(raw)?;
            ensure!(
                descriptor.schema == DESCRIPTOR_SCHEMA,
                "Unknown dependency descriptor"
            );
            descriptor.recipe
        };
        Self::validate_recipe(&recipe)?;
        let sdk = sha256(facet_json::to_string(&recipe.tool_sdk)?.as_bytes());
        Ok((recipe.recipe_id, recipe.source_lock_sha256, sdk))
    }

    /// Historical receipts use the digest of the serialized SDK transfer.
    pub(super) fn producer_binding(&self) -> (&str, &str, &str) {
        (
            &self.descriptor.recipe.recipe_id,
            &self.descriptor.recipe.source_lock_sha256,
            &self.producer_sdk_sha256,
        )
    }

    fn validate_recipe(receipt: &NamedNfrtInvocationInput) -> Result<()> {
        ensure!(
            receipt.schema == "sfm:named_nfrt_invocation_input@1"
                && receipt.invocation_id.is_empty()
                && receipt.projection_key.is_empty()
                && receipt.preparation_identity.is_empty()
                && receipt.original_request_catalog_identity.is_empty()
                && receipt.supplement_identity.is_empty()
                && matches!(receipt.environment.as_str(), "dev" | "release")
                && receipt.fresh_work_root_required
                && !receipt.intermediate_cache_restore
                && !receipt.intermediate_cache_persistence
                && !receipt.launcher_probing
                && !receipt.native_execution_enabled
                && !receipt.os_filesystem_attested,
            "Local dependency descriptor lost its closed-input source boundary"
        );
        canonical_sha256(&receipt.source_lock_sha256)?;
        canonical_sha256(&receipt.supplement_sha256)?;
        ensure!(
            !receipt.inputs.is_empty()
                && receipt.inputs.len() <= 8192
                && receipt.compiler_release > 0
                && u32::from(receipt.compiler_release) <= receipt.tool_sdk.major
                && u32::from(receipt.minimum_tool_jvm) <= receipt.tool_sdk.major,
            "Local dependency descriptor has invalid input or compiler bounds"
        );
        for input in &receipt.inputs {
            ensure!(
                input.bytes > 0 && input.bytes <= 512 * 1024 * 1024,
                "Local dependency input length is invalid"
            );
            canonical_sha256(&input.full_sha256)?;
        }
        Ok(())
    }
}

fn clear_owner_labels(receipt: &mut NamedNfrtInvocationInput) {
    receipt.invocation_id.clear();
    receipt.projection_key.clear();
    receipt.preparation_identity.clear();
    receipt.original_request_catalog_identity.clear();
    receipt.supplement_identity.clear();
}

fn canonical_sha256(value: &str) -> Result<String> {
    let raw = value.strip_prefix("sha256:").unwrap_or(value);
    ensure!(
        raw.len() == 64
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "Local dependency identity requires complete lowercase SHA-256"
    );
    Ok(format!("sha256:{raw}"))
}

#[cfg(test)]
pub(super) fn fixture_key() -> LocalDependencyKey {
    fixture_key_with_transformer(Some(b"access transformer"))
}

#[cfg(test)]
pub(super) fn fixture_key_with_transformer(transformer: Option<&[u8]>) -> LocalDependencyKey {
    LocalDependencyKey::from_receipt(
        fixture_receipt(),
        &sha256(b"held-sdk"),
        &sha256(b"full-sdk"),
        transformer,
    )
    .unwrap()
}

#[cfg(test)]
pub(super) fn fixture_receipt() -> NamedNfrtInvocationInput {
    use super::nfrt_launch_contract::NfrtInputSnapshotExport;
    use super::nfrt_launch_contract::NfrtToolSdkTransfer;
    NamedNfrtInvocationInput {
        schema: "sfm:named_nfrt_invocation_input@1".to_owned(),
        invocation_id: "invocation-source-one".to_owned(),
        projection_key: "sfm-one/mc-1.20.3".to_owned(),
        environment: "release".to_owned(),
        target_id: "1.20.3".to_owned(),
        minecraft_version: "1.20.3".to_owned(),
        recipe_id: "sfm:released-native-inputs/4.34.0/1.20.3@1".to_owned(),
        preparation_identity: sha256(b"sfm source preparation one"),
        source_lock_sha256: sha256(b"source-lock"),
        original_request_catalog_identity: sha256(b"catalog owner one"),
        supplement_identity: sha256(b"supplement owner one"),
        supplement_sha256: sha256(b"exact child supplement"),
        compiler_release: 17,
        minimum_tool_jvm: 21,
        tool_sdk: NfrtToolSdkTransfer {
            major: 21,
            selection: "explicit".to_owned(),
            original_archive_url: None,
            original_archive_sha512: None,
            supplied_executable_bytes: 4,
            supplied_executable_sha256: sha256(b"java"),
            actual_sdk_rechecked: false,
        },
        java_trust_sha256: None,
        functions: Vec::new(),
        joined_steps_json: vec!["{\"step\":\"dependency-transform\"}".to_owned()],
        ordered_dependency_rows: Vec::new(),
        ordered_runtime_roots: Vec::new(),
        ordered_transitive_runtime_rows: Vec::new(),
        inputs: vec![NfrtInputSnapshotExport {
            request_key: "version_json".to_owned(),
            coordinate: None,
            exact_url: Some("https://fixture.invalid/version.json".to_owned()),
            origin: "original_schema2_pin".to_owned(),
            original_identity: sha256(b"version"),
            snapshot_relative_path: "inputs/artifacts/0000.bin".to_owned(),
            bytes: 7,
            full_sha256: sha256(b"version"),
        }],
        required_clean_environment_names: vec!["JAVA_TOOL_OPTIONS".to_owned()],
        fresh_work_root_required: true,
        intermediate_cache_restore: false,
        intermediate_cache_persistence: false,
        launcher_probing: false,
        os_filesystem_attested: false,
        native_execution_enabled: false,
        unresolved_execution_gates: vec!["separate native admission".to_owned()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(receipt: NamedNfrtInvocationInput, transformer: Option<&[u8]>) -> LocalDependencyKey {
        LocalDependencyKey::from_receipt(
            receipt,
            &sha256(b"held-sdk"),
            &sha256(b"full-sdk"),
            transformer,
        )
        .unwrap()
    }

    #[test]
    fn source_owner_and_invocation_changes_do_not_invalidate_dependency_key() {
        let original = key(fixture_receipt(), None);
        for field in 0..5 {
            let mut changed = fixture_receipt();
            match field {
                0 => changed.invocation_id = "new-invocation".to_owned(),
                1 => changed.projection_key = "other-projection/mc-1.20.3".to_owned(),
                2 => changed.preparation_identity = sha256(b"changed sfm main or test source"),
                3 => changed.original_request_catalog_identity = sha256(b"changed catalog label"),
                _ => changed.supplement_identity = sha256(b"changed supplement label"),
            }
            assert_eq!(key(changed, None), original);
        }
    }

    #[test]
    fn actual_recipe_pin_order_and_compiler_changes_invalidate_dependency_key() {
        let original = key(fixture_receipt(), None);
        for field in 0..9 {
            let mut changed = fixture_receipt();
            match field {
                0 => changed.source_lock_sha256 = sha256(b"different lock"),
                1 => changed.supplement_sha256 = sha256(b"different child supplement"),
                2 => changed.inputs[0].full_sha256 = sha256(b"different input bytes"),
                3 => changed.compiler_release = 18,
                4 => changed.joined_steps_json.push("{}".to_owned()),
                5 => changed.inputs[0].original_identity = sha256(b"different original pin"),
                6 => changed
                    .required_clean_environment_names
                    .push("CLASSPATH".to_owned()),
                7 => changed.java_trust_sha256 = Some(sha256(b"different trust store")),
                _ => changed.target_id = "different reviewed target".to_owned(),
            }
            assert_ne!(key(changed, None), original);
        }
        let mut first = fixture_receipt();
        let mut second = first.inputs[0].clone();
        second.request_key = "second-role".to_owned();
        first.inputs.push(second);
        let mut reordered = first.clone();
        reordered.inputs.reverse();
        assert_ne!(key(first, None), key(reordered, None));
    }

    #[test]
    fn absent_empty_and_changed_access_transformers_are_distinct() {
        let values = [
            None,
            Some(b"".as_slice()),
            Some(b"one".as_slice()),
            Some(b"two".as_slice()),
        ];
        let keys = values.map(|value| key(fixture_receipt(), value).digest());
        assert_eq!(
            keys.iter().collect::<std::collections::BTreeSet<_>>().len(),
            4
        );
    }

    #[test]
    fn sdk_and_image_are_bound_independently() {
        for (sdk, image) in [
            (b"other-sdk".as_slice(), b"full-sdk".as_slice()),
            (b"held-sdk", b"other-image"),
        ] {
            let changed = LocalDependencyKey::from_receipt(
                fixture_receipt(),
                &sha256(sdk),
                &sha256(image),
                Some(b"access transformer"),
            )
            .unwrap();
            assert_ne!(changed.digest(), fixture_key().digest());
        }
    }

    #[test]
    fn serialized_keys_include_the_producer_revision() {
        let key = fixture_key();
        assert_eq!(key, fixture_key());
        let mut descriptor: LocalDependencyDescriptor =
            facet_json::from_str(key.descriptor_json()).unwrap();
        assert_eq!(
            descriptor.producer_format_revision,
            PRODUCER_FORMAT_REVISION
        );
        assert_eq!(
            facet_json::to_string(&descriptor).unwrap(),
            key.descriptor_json()
        );
        descriptor.producer_format_revision += 1;
        let next = sha256(facet_json::to_string(&descriptor).unwrap().as_bytes());
        assert_ne!(next.trim_start_matches("sha256:"), key.digest());
    }
}
