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
    #[cfg(any(test, target_os = "linux"))]
    digest: String,
    producer_sdk_sha256: String,
}

pub(super) struct StoredProducer {
    pub directory: String,
    pub recipe: String,
    pub lock: String,
    pub sdk: String,
    pub matches_request: bool,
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
        // A compiler receipt may identify the producer inputs, including tool bytes.
        // The source lock belongs to the project that requested the transformation.
        #[cfg(any(test, target_os = "linux"))]
        let digest = {
            let mut producer = descriptor.clone();
            producer.recipe.source_lock_sha256.clear();
            producer.recipe.supplement_sha256.clear();
            sha256(facet_json::to_string(&producer)?.as_bytes())
                .trim_start_matches("sha256:")
                .to_owned()
        };
        Ok(Self {
            descriptor,
            descriptor_json,
            #[cfg(any(test, target_os = "linux"))]
            digest,
            producer_sdk_sha256,
        })
    }

    #[cfg(any(test, target_os = "linux"))]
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

    /// The recipe and JVM major identify the producer slot. The entry records the
    /// actual inputs used so a changed tool or mapping cannot reuse older bytes.
    pub(super) fn directory_name(&self) -> String {
        Self::recipe_directory(&self.descriptor)
    }

    fn recipe_directory(descriptor: &LocalDependencyDescriptor) -> String {
        let recipe = &descriptor.recipe;
        let variant = if descriptor.access_transformer_sha256.is_some() {
            "at"
        } else {
            "plain"
        };
        let id = recipe.recipe_id.replace(':', "_").replace('/', "+");
        format!(
            "neoform-{id}-{}-{}-jdk{}-{variant}",
            descriptor.os, descriptor.arch, recipe.tool_sdk.major
        )
    }

    #[cfg(test)]
    pub(super) fn fixture_v1_descriptor(&self) -> Result<String> {
        let d = &self.descriptor;
        Ok(facet_json::to_string(&(
            ("sfm:local_dependency_descriptor@1", &d.os, &d.arch),
            (
                &d.sdk_identity,
                &d.sdk_image_identity,
                sha256(b"previous binary"),
            ),
            (&d.access_transformer_sha256, &d.recipe),
        ))?)
    }

    fn decode_descriptor(raw: &str) -> Result<LocalDependencyDescriptor> {
        ensure!(
            raw.len() <= MAX_DESCRIPTOR_BYTES,
            "Oversized dependency descriptor"
        );
        let descriptor = if raw.starts_with('[') {
            type LegacyDescriptor = (
                (String, String, String),
                (String, String, String),
                (Option<String>, NamedNfrtInvocationInput),
            );
            let (
                (schema, os, arch),
                (sdk_identity, sdk_image_identity, _cli),
                (access_transformer_sha256, recipe),
            ): LegacyDescriptor = facet_json::from_str(raw)?;
            ensure!(
                schema == "sfm:local_dependency_descriptor@1",
                "Unknown historical dependency descriptor"
            );
            LocalDependencyDescriptor {
                schema: DESCRIPTOR_SCHEMA.to_owned(),
                producer_format_revision: 1,
                os,
                arch,
                sdk_identity,
                sdk_image_identity,
                access_transformer_sha256,
                recipe,
            }
        } else {
            facet_json::from_str(raw)?
        };
        ensure!(
            descriptor.schema == DESCRIPTOR_SCHEMA,
            "Unknown dependency descriptor"
        );
        Self::validate_recipe(&descriptor.recipe)?;
        Ok(descriptor)
    }

    pub(super) fn stored_producer(raw: &str, request: Option<&Self>) -> Result<StoredProducer> {
        let mut stored = Self::decode_descriptor(raw)?;
        let directory = Self::recipe_directory(&stored);
        let recipe = stored.recipe.recipe_id.clone();
        let lock = stored.recipe.source_lock_sha256.clone();
        let sdk = sha256(facet_json::to_string(&stored.recipe.tool_sdk)?.as_bytes());
        let matches_request = request.is_some_and(|request| {
            // The stored labels identify the documents used for the original build.
            // The descriptor compares their selected artifacts and ordered classpaths directly.
            stored
                .recipe
                .source_lock_sha256
                .clone_from(&request.descriptor.recipe.source_lock_sha256);
            stored
                .recipe
                .supplement_sha256
                .clone_from(&request.descriptor.recipe.supplement_sha256);
            stored == request.descriptor
        });
        Ok(StoredProducer {
            directory,
            recipe,
            lock,
            sdk,
            matches_request,
        })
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
        ensure!(
            !receipt.recipe_id.is_empty()
                && receipt.recipe_id.len() <= 144
                && receipt
                    .recipe_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b":/.-@".contains(&b)),
            "Nonportable NeoForm recipe identifier"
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
        for field in 0..7 {
            let mut changed = fixture_receipt();
            match field {
                0 => changed.invocation_id = "new-invocation".to_owned(),
                1 => changed.projection_key = "other-projection/mc-1.20.3".to_owned(),
                2 => changed.preparation_identity = sha256(b"changed sfm main or test source"),
                3 => changed.original_request_catalog_identity = sha256(b"changed catalog label"),
                4 => changed.source_lock_sha256 = sha256(b"unrelated lock edit"),
                5 => changed.supplement_sha256 = sha256(b"selected pins from the same manifest"),
                _ => changed.supplement_identity = sha256(b"changed supplement label"),
            }
            let changed = key(changed, None);
            assert_eq!(changed.directory_name(), original.directory_name());
            assert_eq!(changed.digest(), original.digest());
            assert!(
                LocalDependencyKey::stored_producer(original.descriptor_json(), Some(&changed))
                    .unwrap()
                    .matches_request
            );
        }
    }

    #[test]
    fn historical_and_current_stores_match_selected_tool_bytes_and_order() -> Result<()> {
        let receipt: NamedNfrtInvocationInput =
            facet_json::from_str(include_str!("fixtures/derived-contract-26.json"))?;
        let stored = key(receipt.clone(), None);
        let legacy = stored.fixture_v1_descriptor()?;
        let mut request = receipt;
        request.source_lock_sha256 = sha256(b"unrelated project change");
        request.supplement_sha256 = sha256(b"selected pins in the child supplement");
        for descriptor in [legacy.as_str(), stored.descriptor_json()] {
            let accepts = |recipe| -> Result<bool> {
                Ok(
                    LocalDependencyKey::stored_producer(descriptor, Some(&key(recipe, None)))?
                        .matches_request,
                )
            };
            assert!(accepts(request.clone())?);
            for coord in [
                "net.neoforged:neoform:26.1.2-1@zip",
                "net.neoforged:neoforge:26.1.2.72:userdev",
                "net.neoforged.jst:jst-cli-bundle:2.0.8",
            ] {
                let mut changed = request.clone();
                let artifact = changed
                    .inputs
                    .iter_mut()
                    .find(|input| input.coordinate.as_deref() == Some(coord))
                    .unwrap();
                artifact.full_sha256 = sha256(b"changed producer input");
                assert!(!accepts(changed)?, "{coord}");
            }
            let mut reordered = request.clone();
            let function = reordered
                .functions
                .iter_mut()
                .find(|f| f.classpath.len() > 1)
                .unwrap();
            function.classpath.swap(0, 1);
            assert!(!accepts(reordered)?);
        }
        Ok(())
    }

    #[test]
    fn actual_recipe_pin_order_and_compiler_changes_invalidate_dependency_key() {
        let original = key(fixture_receipt(), None);
        for field in 2..9 {
            let mut changed = fixture_receipt();
            match field {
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
        let raw = facet_json::to_string(&descriptor).unwrap();
        assert!(
            !LocalDependencyKey::stored_producer(&raw, Some(&key))
                .unwrap()
                .matches_request
        );
    }
}
