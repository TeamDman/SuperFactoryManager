//! Resolve NeoForm requests from the toolchain declared by the selected project lock.

use super::development_nfrt_dependencies::DevelopmentNfrtDependencies;
use super::prepared_dependency_inputs::PreparedDependencyInputs;
use super::provenance::sha256;
use crate::toolchain_lockfile_schema::neoform::NeoformArtifact;
use crate::toolchain_lockfile_schema::neoform::NeoformToolchain;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::io::Cursor;
use std::io::Read;
use std::sync::Arc;

const MAX_PARENT_BYTES: usize = 128 * 1024 * 1024;
const MAX_PARENT_ENTRY_BYTES: u64 = 1024 * 1024;
const MAX_CHILD_BYTES: usize = 64 * 1024 * 1024;

/// Records the selected project, tools and libraries for a NeoForm invocation.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtChildSupplementReceipt {
    pub schema: String,
    pub target_id: String,
    pub minecraft_version: String,
    pub recipe_id: String,
    pub source_lock_sha256: String,
    pub original_request_catalog_identity: String,
    /// Digest of the selected target's tool pins, parent pins and ordered function classpaths.
    pub supplement_sha256: String,
    /// Digest of the source-library pins scoped to this target.
    pub source_library_supplement_sha256: String,
    pub supplement_identity: String,
    pub source_tool_coordinates: Vec<String>,
    pub compiler_release: u16,
    pub minimum_tool_jvm: u16,
    pub original_lock_immutable: bool,
    pub parent_bytes_verification: String,
    pub native_execution_enabled: bool,
}

/// Target-bound exact request; callers cannot replace coordinates or pins.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NfrtChildRequest {
    supplement_identity: String,
    coordinate: String,
    exact_url: String,
    sha256: String,
    bytes: usize,
}

impl NfrtChildRequest {
    fn new(identity: &str, coordinate: &str, url: &str, sha256: &str, bytes: usize) -> Self {
        Self {
            supplement_identity: identity.to_owned(),
            coordinate: coordinate.to_owned(),
            exact_url: url.to_owned(),
            sha256: sha256.to_owned(),
            bytes,
        }
    }

    #[must_use]
    pub fn coordinate(&self) -> &str {
        &self.coordinate
    }

    #[must_use]
    pub fn exact_url(&self) -> &str {
        &self.exact_url
    }

    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    #[must_use]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

/// Evidence that caller-supplied parent bytes and its exact entry were checked.
/// It is deliberately not a subprocess permission or a reusable cache path.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtParentByteReceipt {
    pub supplement_identity: String,
    pub coordinate: String,
    pub original_content_hash: String,
    pub bytes: usize,
    pub sha256: String,
    pub entry: String,
    pub entry_sha256: String,
}

#[derive(Clone, Debug)]
pub struct NfrtChildIdentitySupplement {
    original: SupplementOriginal,
    toolchain: NeoformToolchain,
    receipt: NfrtChildSupplementReceipt,
}

#[derive(Clone, Debug)]
enum SupplementOriginal {
    Released(Arc<PreparedDependencyInputs>),
    Development(Arc<DevelopmentNfrtDependencies>),
}

impl SupplementOriginal {
    fn verify_parent(&self, coordinate: &str, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Released(inputs) => {
                inputs.verify_artifact_bytes(&inputs.coordinate(coordinate, false)?, bytes, false)
            }
            Self::Development(inputs) => {
                inputs.verify_artifact_bytes(&inputs.coordinate(coordinate, false)?, bytes, false)
            }
        }
    }
}

impl NfrtChildIdentitySupplement {
    pub(crate) fn from_prepared(
        original: Arc<PreparedDependencyInputs>,
        refresh: bool,
    ) -> Result<Self> {
        refuse_refresh(refresh)?;
        let locked = original
            .neoform()
            .ok_or_else(|| eyre::eyre!("selected release lock has no NeoForm toolchain"))?;
        for parent in &locked.parents {
            let request = original.coordinate(&parent.coordinate, false)?;
            ensure!(
                request.original_content_hash() == parent.original_content_hash,
                "NeoForm parent differs from release artifact: {}",
                parent.coordinate
            );
        }
        let owner = original.receipt();
        let receipt = locked.receipt(
            &owner.target_id,
            &owner.minecraft_version,
            &owner.recipe_id,
            &owner.source_lock_sha256,
            &owner.request_catalog_identity,
        )?;
        Ok(Self {
            toolchain: locked.clone(),
            receipt,
            original: SupplementOriginal::Released(original),
        })
    }

    pub(crate) fn from_development(
        original: Arc<DevelopmentNfrtDependencies>,
        refresh: bool,
    ) -> Result<Self> {
        refuse_refresh(refresh)?;
        let locked = original
            .effective_profile()
            .neoform
            .as_ref()
            .ok_or_else(|| eyre::eyre!("selected development lock has no NeoForm toolchain"))?;
        for parent in &locked.parents {
            let request = original.coordinate(&parent.coordinate, false)?;
            ensure!(
                original.artifact_pin(&request)?.hash.to_string() == parent.original_content_hash,
                "NeoForm parent differs from development artifact: {}",
                parent.coordinate
            );
        }
        let owner = original.receipt();
        let recipe = format!("sfm:development-native-inputs/{}@1", owner.target_id);
        let receipt = locked.receipt(
            &owner.target_id,
            &owner.minecraft_version,
            &recipe,
            &owner.source_lock_sha256,
            &owner.request_catalog_identity,
        )?;
        Ok(Self {
            toolchain: locked.clone(),
            receipt,
            original: SupplementOriginal::Development(original),
        })
    }

    #[must_use]
    pub fn receipt(&self) -> &NfrtChildSupplementReceipt {
        &self.receipt
    }

    pub fn coordinate(&self, coordinate: &str, refresh: bool) -> Result<NfrtChildRequest> {
        refuse_refresh(refresh)?;
        let artifact = self
            .toolchain
            .artifacts
            .iter()
            .find(|a| a.coordinate == coordinate)
            .ok_or_else(|| eyre::eyre!("unknown NeoForm artifact: {coordinate}"))?;
        Ok(artifact.request(&self.receipt.supplement_identity))
    }

    pub fn exact_url(&self, url: &str, refresh: bool) -> Result<NfrtChildRequest> {
        refuse_refresh(refresh)?;
        let artifact = self
            .toolchain
            .artifacts
            .iter()
            .find(|a| a.url == url)
            .ok_or_else(|| eyre::eyre!("unknown NeoForm artifact URL: {url}"))?;
        Ok(artifact.request(&self.receipt.supplement_identity))
    }

    pub fn source_requests(&self, refresh: bool) -> Result<Vec<NfrtChildRequest>> {
        refuse_refresh(refresh)?;
        self.toolchain
            .tools
            .iter()
            .map(|key| self.coordinate(key, false))
            .collect()
    }

    pub fn source_library_requests(&self, refresh: bool) -> Result<Vec<NfrtChildRequest>> {
        refuse_refresh(refresh)?;
        self.toolchain
            .libraries
            .iter()
            .map(|key| self.coordinate(key, false))
            .collect()
    }

    pub fn function_requests(
        &self,
        node: &str,
        expected_coordinates: &[String],
        refresh: bool,
    ) -> Result<Vec<NfrtChildRequest>> {
        refuse_refresh(refresh)?;
        let function = self
            .toolchain
            .function_classpaths
            .iter()
            .find(|f| f.node == node)
            .ok_or_else(|| eyre::eyre!("unknown NeoForm function: {node}"))?;
        ensure!(
            function.coordinates == expected_coordinates,
            "NeoForm function classpath differs from its parent request"
        );
        function
            .coordinates
            .iter()
            .map(|key| self.coordinate(key, false))
            .collect()
    }

    /// Check supplied cache/download bytes, without opening or repairing paths.
    ///
    /// # Errors
    /// Rejects a foreign/forged request, refresh, wrong length or full SHA-256.
    pub fn verify_child_bytes(
        &self,
        request: &NfrtChildRequest,
        bytes: &[u8],
        refresh: bool,
    ) -> Result<()> {
        refuse_refresh(refresh)?;
        let expected = self.coordinate(&request.coordinate, false)?;
        ensure!(
            request == &expected,
            "NFRT child handle belongs to another supplement or was changed"
        );
        verify_exact_bytes(bytes, request.bytes, &request.sha256, MAX_CHILD_BYTES)
    }

    /// Verify an original parent and one bounded exact ZIP/JAR entry.
    ///
    /// The lock pins both the parent archive and the specific entry used to
    /// determine its tool requests.
    ///
    /// # Errors
    /// Rejects unknown parents/refresh before processing supplied bytes; then
    /// rejects wrong hashes, duplicates, oversized or mismatching entries.
    pub fn verify_parent_bytes(
        &self,
        coordinate: &str,
        bytes: &[u8],
        refresh: bool,
    ) -> Result<NfrtParentByteReceipt> {
        refuse_refresh(refresh)?;
        let parent = self
            .toolchain
            .parents
            .iter()
            .find(|parent| parent.coordinate == coordinate)
            .ok_or_else(|| eyre::eyre!("NFRT supplement has no selected original parent"))?;
        verify_exact_bytes(bytes, parent.bytes, &parent.sha256, MAX_PARENT_BYTES)?;
        self.original.verify_parent(coordinate, bytes)?;
        let entry = bounded_unique_entry(bytes, &parent.entry)?;
        ensure!(
            sha256(&entry) == format!("sha256:{}", parent.entry_sha256),
            "NFRT parent entry differs from authenticated request witness"
        );
        Ok(NfrtParentByteReceipt {
            supplement_identity: self.receipt.supplement_identity.clone(),
            coordinate: parent.coordinate.clone(),
            original_content_hash: parent.original_content_hash.clone(),
            bytes: bytes.len(),
            sha256: format!("sha256:{}", parent.sha256),
            entry: parent.entry.clone(),
            entry_sha256: format!("sha256:{}", parent.entry_sha256),
        })
    }
}

impl NeoformArtifact {
    fn request(&self, identity: &str) -> NfrtChildRequest {
        NfrtChildRequest::new(
            identity,
            &self.coordinate,
            &self.url,
            &self.sha256,
            self.bytes,
        )
    }
}

impl NeoformToolchain {
    fn receipt(
        &self,
        target_id: &str,
        minecraft_version: &str,
        recipe_id: &str,
        lock_sha: &str,
        catalog: &str,
    ) -> Result<NfrtChildSupplementReceipt> {
        // Preserve the producer input identities recorded by existing receipts.
        let pin_tuple = |key: &String| {
            let pin = self
                .artifacts
                .iter()
                .find(|p| p.coordinate == *key)
                .ok_or_else(|| eyre::eyre!("absent NeoForm pin: {key}"))?;
            Ok::<_, eyre::Report>((&pin.coordinate, &pin.url, &pin.sha256, pin.bytes))
        };
        let mut tools = self
            .tools
            .iter()
            .map(pin_tuple)
            .collect::<Result<Vec<_>>>()?;
        tools.sort_by_key(|(coordinate, ..)| *coordinate);
        let libraries = self
            .libraries
            .iter()
            .map(pin_tuple)
            .collect::<Result<Vec<_>>>()?;
        let tool_digest = sha256(
            facet_json::to_vec(&(
                (&self.parents, &self.tools, &self.function_classpaths),
                (self.compiler_release, self.minimum_tool_jvm),
                tools,
            ))?
            .as_slice(),
        );
        let library_digest = sha256(&facet_json::to_vec(&libraries)?);
        let identity = sha256(&facet_json::to_vec(&[
            "sfm:nfrt_child_supplement_identity@2",
            catalog,
            recipe_id,
            &tool_digest,
            &library_digest,
        ])?);
        Ok(NfrtChildSupplementReceipt {
            schema: "sfm:nfrt_child_supplement_receipt@3".into(),
            target_id: target_id.into(),
            minecraft_version: minecraft_version.into(),
            recipe_id: recipe_id.into(),
            source_lock_sha256: lock_sha.into(),
            original_request_catalog_identity: catalog.into(),
            supplement_sha256: tool_digest,
            source_library_supplement_sha256: library_digest,
            supplement_identity: identity,
            source_tool_coordinates: self.tools.clone(),
            compiler_release: self.compiler_release,
            minimum_tool_jvm: self.minimum_tool_jvm,
            original_lock_immutable: true,
            parent_bytes_verification: "required_at_consumption_not_construction".into(),
            native_execution_enabled: false,
        })
    }
}

fn verify_exact_bytes(
    bytes: &[u8],
    expected_len: usize,
    expected_sha256: &str,
    bound: usize,
) -> Result<()> {
    ensure!(
        !bytes.is_empty()
            && bytes.len() <= bound
            && bytes.len() == expected_len
            && sha256(bytes) == format!("sha256:{expected_sha256}"),
        "exact authorized artifact bytes differ in length or full SHA-256"
    );
    Ok(())
}

fn bounded_unique_entry(bytes: &[u8], name: &str) -> Result<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let matches = (0..archive.len())
        .map(|index| Ok(archive.by_index(index)?.name() == name))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|matches| *matches)
        .count();
    ensure!(matches == 1, "parent entry is missing or duplicated");
    let entry = archive.by_name(name)?;
    ensure!(
        !entry.is_dir() && entry.size() <= MAX_PARENT_ENTRY_BYTES,
        "parent entry exceeds its bounded request witness"
    );
    let mut result = Vec::new();
    entry
        .take(MAX_PARENT_ENTRY_BYTES + 1)
        .read_to_end(&mut result)?;
    ensure!(
        result.len() as u64 <= MAX_PARENT_ENTRY_BYTES,
        "parent entry grew past its bounded request witness"
    );
    Ok(result)
}

fn refuse_refresh(refresh: bool) -> Result<()> {
    ensure!(
        !refresh,
        "NFRT child supplement refuses refresh before any caller effects"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
    use crate::source_projection::released_native_inputs::ReleasedNativeRequest;
    use crate::source_projection::released_native_inputs::prepare_released_native_inputs;
    use crate::toolchain_lockfile_schema::ToolchainLockfileDocument;
    use crate::toolchain_lockfile_schema::parse_document;
    use std::collections::BTreeMap;

    #[derive(Facet)]
    struct Recipes {
        targets: Vec<Recipe>,
    }

    #[derive(Facet)]
    struct Recipe {
        target: String,
        minecraft_version: String,
        recipe_id: String,
        platform: Platform,
        source_lock: InputWitness,
        role_input_hashes: Vec<InputWitness>,
    }

    #[derive(Facet)]
    struct Platform {
        java_major: u16,
    }

    #[derive(Facet)]
    struct InputWitness {
        path: String,
    }

    fn prepared(target: &str) -> Result<Arc<PreparedDependencyInputs>> {
        // The historical weak-byte refusal must retain its originally reviewed lock.
        let raw = if target == "26.1.2" {
            include_bytes!("fixtures/released-2612-original-schema2.json").to_vec()
        } else {
            crate::source_projection::core_release_project_role_fixtures::projected_test_lock(
                target, 2,
            )
            .to_vec()
        };
        prepared_lock(target, &raw)
    }

    fn prepared_lock(target: &str, raw: &[u8]) -> Result<Arc<PreparedDependencyInputs>> {
        let recipe = facet_json::from_str::<Recipes>(
            &super::super::released_native_inputs::historical_configuration()?,
        )?
        .targets
        .into_iter()
        .find(|recipe| recipe.target == target)
        .ok_or_else(|| eyre::eyre!("unknown fixture target"))?;
        let roles = super::super::core_release_project_role_fixtures::release_project_role_outputs(
            &recipe.target,
            &recipe
                .role_input_hashes
                .iter()
                .map(|input| input.path.clone())
                .collect(),
        )?;
        let request = ReleasedNativeRequest {
            target_id: &recipe.target,
            minecraft_version: &recipe.minecraft_version,
            java_major: recipe.platform.java_major,
            recipe_id: &recipe.recipe_id,
            refresh: false,
        };
        Ok(Arc::new(PreparedDependencyInputs::from_released(
            prepare_released_native_inputs(&request, raw, &roles, &BTreeMap::new())?,
            false,
        )?))
    }

    #[test]
    fn mirror_is_selected_by_lock_and_must_name_the_pinned_artifact() -> Result<()> {
        let raw = projected_test_lock("1.20.2", 2);
        let ToolchainLockfileDocument::V2 { mut lockfile, .. } =
            parse_document(std::str::from_utf8(raw)?)?
        else {
            unreachable!()
        };
        let pin = &mut lockfile.neoform.as_mut().unwrap().artifacts[0];
        let coordinate = pin.coordinate.clone();
        let path = pin.maven_path()?.to_string_lossy().replace('\\', "/");
        let mirror = format!("https://mirror.example/tools/{path}");
        pin.url.clone_from(&mirror);
        let selected = NfrtChildIdentitySupplement::from_prepared(
            prepared_lock("1.20.2", &facet_json::to_vec(&lockfile)?)?,
            false,
        )?;
        assert_eq!(selected.coordinate(&coordinate, false)?.exact_url(), mirror);
        assert_eq!(selected.exact_url(&mirror, false)?.coordinate(), coordinate);
        lockfile.neoform.as_mut().unwrap().artifacts[0].url =
            "https://mirror.example/wrong.jar".into();
        assert!(prepared_lock("1.20.2", &facet_json::to_vec(&lockfile)?).is_err());
        Ok(())
    }

    #[test]
    fn source_libraries_and_function_tools_keep_their_order_and_scope() -> Result<()> {
        for id in ["1.20.2", "1.20.3", "1.20.4", "1.21.0", "1.21.1", "26.1.2"] {
            let raw = projected_test_lock(id, 2);
            let ToolchainLockfileDocument::V2 { lockfile, .. } =
                parse_document(std::str::from_utf8(raw)?)?
            else {
                unreachable!()
            };
            let pinned = lockfile.neoform.expect("NeoForm toolchain");
            assert_eq!(pinned.tools.len(), if id == "26.1.2" { 5 } else { 6 });
            if id == "26.1.2" {
                let decompile = pinned
                    .function_classpaths
                    .iter()
                    .find(|f| f.node == "decompile")
                    .unwrap();
                assert_eq!(
                    decompile.coordinates,
                    [
                        "org.vineflower:vineflower:1.11.2",
                        "net.neoforged:vineflower-plugins:0.1.5"
                    ]
                );
                continue;
            }
            let selected = NfrtChildIdentitySupplement::from_prepared(prepared(id)?, false)?;
            assert_eq!(
                selected
                    .source_requests(false)?
                    .iter()
                    .map(|r| r.coordinate())
                    .collect::<Vec<_>>(),
                pinned.tools
            );
            assert_eq!(
                selected
                    .source_library_requests(false)?
                    .iter()
                    .map(|r| r.coordinate())
                    .collect::<Vec<_>>(),
                pinned.libraries
            );
            for function in &pinned.function_classpaths {
                assert!(
                    selected
                        .function_requests(&function.node, &function.coordinates, false)
                        .is_ok()
                );
                assert!(
                    selected
                        .function_requests(&function.node, &[], false)
                        .is_err()
                );
            }
            assert!(selected.coordinate("missing:tool:1", false).is_err());
            assert!(selected.source_requests(true).is_err());
        }
        assert!(NfrtChildIdentitySupplement::from_prepared(prepared("1.19.2")?, false).is_err());
        Ok(())
    }

    #[test]
    fn lock_writers_and_dev_profiles_preserve_neoform_pins() -> Result<()> {
        let raw = projected_test_lock("1.21.1", 4);
        let document = parse_document(std::str::from_utf8(raw)?)?;
        let ToolchainLockfileDocument::V4(lock) = document else {
            unreachable!()
        };
        let expected = lock.neoform.as_ref().unwrap();
        for profile in ["rust-toolchain", "gradle"] {
            let effective = lock.effective_lockfile(profile)?;
            assert_eq!(effective.neoform.as_ref(), Some(expected));
            assert_eq!(
                parse_document(&effective.to_canonical_json()?)?.neoform(),
                Some(expected)
            );
        }
        assert_eq!(
            parse_document(&lock.to_canonical_json()?)?.neoform(),
            Some(expected)
        );
        let v2 = projected_test_lock("1.21.1", 2);
        let ToolchainLockfileDocument::V2 { lockfile, .. } =
            parse_document(std::str::from_utf8(v2)?)?
        else {
            unreachable!()
        };
        let engine = lockfile.into_latest();
        assert_eq!(
            parse_document(&facet_json::to_string(&engine)?)?.neoform(),
            Some(expected)
        );
        Ok(())
    }

    #[test]
    fn switched_same_length_pins_reject_original_bytes_and_foreign_handles() -> Result<()> {
        let original = prepared("1.20.2")?;
        let mut selected = NfrtChildIdentitySupplement::from_prepared(original, false)?;
        let pin = &mut selected.toolchain.artifacts[0];
        let key = pin.coordinate.clone();
        pin.bytes = 3;
        pin.sha256 = sha256(b"one").trim_start_matches("sha256:").into();
        let old = selected.coordinate(&key, false)?;
        selected.verify_child_bytes(&old, b"one", false)?;
        selected.toolchain.artifacts[0].sha256 =
            sha256(b"two").trim_start_matches("sha256:").into();
        let new = selected.coordinate(&key, false)?;
        assert!(selected.verify_child_bytes(&new, b"one", false).is_err());
        assert!(selected.verify_child_bytes(&old, b"one", false).is_err());
        selected.verify_child_bytes(&new, b"two", false)?;
        Ok(())
    }
    #[test]
    fn pure_byte_verifier_checks_full_hash_length_and_bounded_unique_entry() -> Result<()> {
        let bytes = b"synthetic verifier fixture";
        let digest = sha256(bytes);
        let raw_digest = digest
            .strip_prefix("sha256:")
            .ok_or_else(|| eyre::eyre!("digest prefix missing"))?;
        verify_exact_bytes(bytes, bytes.len(), raw_digest, 1024)?;
        ensure!(
            verify_exact_bytes(b"changed verifier fixture", bytes.len(), raw_digest, 1024).is_err()
                && verify_exact_bytes(bytes, bytes.len() + 1, raw_digest, 1024).is_err()
                && verify_exact_bytes(bytes, bytes.len(), raw_digest, bytes.len() - 1).is_err(),
            "byte verifier accepted changed/truncated/oversized data"
        );
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("config.json", zip::write::SimpleFileOptions::default())?;
        std::io::Write::write_all(&mut writer, br#"{"fixture":"identity"}"#)?;
        let archive = writer.finish()?.into_inner();
        ensure!(
            bounded_unique_entry(&archive, "config.json")? == br#"{"fixture":"identity"}"#
                && bounded_unique_entry(&archive, "tools.properties").is_err()
                && bounded_unique_entry(b"not a ZIP", "config.json").is_err(),
            "bounded parent entry verifier accepted an unavailable entry"
        );
        Ok(())
    }
}
