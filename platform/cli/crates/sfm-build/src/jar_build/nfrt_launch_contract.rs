//! Strict, pure named NFRT input export. No writer or execution entry point.
//!
//! This registered module consumes the real checked project, immutable release
//! or captured-development requests and approved child supplement. Supplied bytes are checked
//! before immutable in-memory copies/serialization. It does not attest that a
//! caller read them from a safe OS handle, create invocation directories, launch
//! a JVM, alter caches or enable native compilation. The later host writer must
//! recheck source ownership and safely create fresh private snapshots.

use super::authenticated_minecraft_inputs::AuthenticatedMinecraftChild;
use super::authenticated_minecraft_inputs::MinecraftCompileDownload;
use super::nfrt_requests::NfrtArtifactRequest;
use super::nfrt_requests::NfrtRequestCatalog;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jdk::ResolvedJava;
use crate::source_projection;
use crate::source_projection::nfrt_child_identity_supplement::NfrtChildIdentitySupplement;
use crate::source_projection::nfrt_child_identity_supplement::NfrtChildRequest;
use crate::source_projection::nfrt_project_owner::NfrtProjectOwner;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use rayon::prelude::IndexedParallelIterator as _;
use rayon::prelude::IntoParallelIterator as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
#[cfg(test)]
use std::fs;
use std::io::Cursor;
use std::io::Read;
use std::iter::once;
use std::result::Result as StdResult;
use std::str::from_utf8;
use std::sync::Arc;

const NFRT: &str = "net.neoforged:neoform-runtime:2.0.19:all";
const MAX_CONTRACT_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOTAL_INPUT_BYTES: usize = 1024 * 1024 * 1024;
const MAX_INPUTS: usize = 8192;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtBundlePolicy {
    pub accepted_version_range: String,
    pub artifact_version: String,
    pub is_obfuscated: bool,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtDependencyRow {
    pub original_dependency_index: Option<usize>,
    pub configuration: String,
    pub requested_coordinate: String,
    pub resolved_coordinate: String,
    pub artifact_index: usize,
    pub artifact_hash: String,
    pub artifact_treatment: String,
    pub data_run_policy: String,
    pub bundle: Option<NfrtBundlePolicy>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtRuntimeRoot {
    pub prepared_dependency_index: usize,
    pub original_dependency_index: Option<usize>,
    pub configuration: String,
    pub resolved_coordinate: String,
}

#[derive(Debug, Facet)]
struct UserdevSourceLibraries {
    libraries: Vec<String>,
}

#[derive(Debug, Facet)]
struct NeoformSourceLibraries {
    libraries: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Facet)]
struct NeoformRecipeConfig {
    steps: BTreeMap<String, Vec<facet_value::Value>>,
    functions: BTreeMap<String, ReviewedFunction>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
struct ReviewedFunction {
    #[facet(default)]
    version: Option<String>,
    #[facet(default)]
    classpath: Option<Vec<String>>,
    #[facet(default)]
    args: Vec<String>,
    #[facet(default)]
    jvmargs: Vec<String>,
    #[facet(default)]
    main_class: Option<String>,
    #[facet(default)]
    repo: Option<String>,
    #[facet(default)]
    java_version: Option<u16>,
}

/// Exact selected JVM transfer metadata, explicitly not a runtime attestation.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtToolSdkTransfer {
    pub major: u32,
    pub selection: String,
    pub original_archive_url: Option<String>,
    pub original_archive_sha512: Option<String>,
    pub supplied_executable_bytes: usize,
    pub supplied_executable_sha256: String,
    pub actual_sdk_rechecked: bool,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtFunctionExport {
    pub node: String,
    pub classpath: Vec<String>,
    pub args: Vec<String>,
    pub jvm_args: Vec<String>,
    pub main_class: Option<String>,
    pub original_repository: Option<String>,
    pub original_java_version: Option<u16>,
}

/// A bounded invocation-relative snapshot, not a machine cache path.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct NfrtInputSnapshotExport {
    pub request_key: String,
    pub coordinate: Option<String>,
    pub exact_url: Option<String>,
    pub origin: String,
    pub original_identity: String,
    pub snapshot_relative_path: String,
    pub bytes: usize,
    pub full_sha256: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Serialized independent authority evidence, not interchangeable lifecycle states."
)]
pub struct NamedNfrtInvocationInput {
    pub schema: String,
    pub invocation_id: String,
    pub projection_key: String,
    pub environment: String,
    pub target_id: String,
    pub minecraft_version: String,
    pub recipe_id: String,
    pub preparation_identity: String,
    pub source_lock_sha256: String,
    pub original_request_catalog_identity: String,
    pub supplement_identity: String,
    pub supplement_sha256: String,
    pub compiler_release: u16,
    pub minimum_tool_jvm: u16,
    pub tool_sdk: NfrtToolSdkTransfer,
    /// Identity of an explicitly selected external trust store, when present.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub java_trust_sha256: Option<String>,
    pub functions: Vec<NfrtFunctionExport>,
    pub joined_steps_json: Vec<String>,
    pub ordered_dependency_rows: Vec<NfrtDependencyRow>,
    pub ordered_runtime_roots: Vec<NfrtRuntimeRoot>,
    pub ordered_transitive_runtime_rows: Vec<NfrtDependencyRow>,
    pub inputs: Vec<NfrtInputSnapshotExport>,
    pub required_clean_environment_names: Vec<String>,
    pub fresh_work_root_required: bool,
    pub intermediate_cache_restore: bool,
    pub intermediate_cache_persistence: bool,
    pub launcher_probing: bool,
    pub os_filesystem_attested: bool,
    pub native_execution_enabled: bool,
    pub unresolved_execution_gates: Vec<String>,
}

/// Private prepared authority; the portable DTO alone cannot create this.
#[derive(Clone, Debug)]
pub struct NfrtExportPlan {
    input: NamedNfrtInvocationInput,
    original: NfrtRequestCatalog,
    supplement: NfrtChildIdentitySupplement,
    originals: Vec<(String, NfrtArtifactRequest)>,
    version_json_url: String,
    children: Vec<NfrtChildRequest>,
    parent_coordinates: Vec<String>,
}

/// Immutable in-memory snapshots; a future writer still needs OS ownership.
#[derive(Clone, Debug)]
pub struct PreparedNfrtInvocationInput {
    pub(crate) host: MinecraftToolchainEnvironment,
    receipt: NamedNfrtInvocationInput,
    snapshots: Vec<Arc<[u8]>>,
    serialized: String,
    source_pin_origin: &'static str,
    java_trust: Option<Arc<super::java_trust::JavaTrust>>,
}

impl PreparedNfrtInvocationInput {
    pub(crate) fn with_java_trust(
        mut self,
        trust: Option<Arc<super::java_trust::JavaTrust>>,
    ) -> Result<Self> {
        super::java_trust::JavaTrust::recheck_optional(trust.as_deref())?;
        self.receipt.java_trust_sha256 =
            trust.as_deref().map(super::java_trust::JavaTrust::identity);
        self.serialized = facet_json::to_string(&self.receipt)?;
        ensure!(
            self.serialized.len() <= MAX_CONTRACT_BYTES,
            "NFRT serialized input contract exceeds bounded bytes"
        );
        self.java_trust = trust;
        Ok(self)
    }

    pub(crate) fn java_trust(&self) -> Option<&super::java_trust::JavaTrust> {
        self.java_trust.as_deref()
    }

    pub(crate) fn recheck_java_trust(&self) -> Result<()> {
        if let Some(trust) = self.java_trust() {
            ensure!(
                self.receipt.java_trust_sha256.as_deref() == Some(trust.identity().as_str()),
                "NFRT trust store differs from the prepared contract"
            );
            trust.recheck()?;
        } else {
            ensure!(
                self.receipt.java_trust_sha256.is_none(),
                "NFRT trust store authority is missing"
            );
        }
        Ok(())
    }
    /// Derived from the retained request catalog, never from a portable DTO.
    pub(crate) fn source_pin_origin(&self) -> &'static str {
        self.source_pin_origin
    }

    #[must_use]
    pub fn receipt(&self) -> &NamedNfrtInvocationInput {
        &self.receipt
    }
    #[must_use]
    pub fn serialized(&self) -> &str {
        &self.serialized
    }
    #[must_use]
    pub fn snapshots(&self) -> &[Arc<[u8]>] {
        &self.snapshots
    }
    #[must_use]
    pub fn contract_identity(&self) -> String {
        sha256(self.serialized.as_bytes())
    }
}

#[cfg(test)]
#[test]
fn external_java_trust_is_bound_to_contract_and_rechecked() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path().join("trust");
    fs::write(&path, b"approved store")?;
    let trust = Arc::new(super::java_trust::JavaTrust::capture(
        &path,
        &sha256(b"approved store"),
    )?);
    let receipt = super::local_dependency_key::fixture_receipt();
    let serialized = facet_json::to_string(&receipt)?;
    let original = sha256(serialized.as_bytes());
    let prepared = PreparedNfrtInvocationInput {
        receipt,
        snapshots: Vec::new(),
        serialized,
        source_pin_origin: "synthetic-no-inputs",
        host: MinecraftToolchainEnvironment::default(),
        java_trust: None,
    };
    let prepared = prepared.with_java_trust(Some(trust))?;
    ensure!(
        prepared.contract_identity() != original,
        "trust selection did not change contract identity"
    );
    ensure!(
        prepared.receipt().java_trust_sha256.as_deref() == Some(sha256(b"approved store").as_str()),
        "trust digest missing"
    );
    prepared.recheck_java_trust()?;
    #[cfg(windows)]
    assert_eq!(
        fs::write(&path, b"changed store")
            .unwrap_err()
            .raw_os_error(),
        Some(32)
    );
    #[cfg(windows)]
    prepared.recheck_java_trust()?;
    #[cfg(not(windows))]
    {
        std::fs::write(&path, b"changed store")?;
        ensure!(
            prepared.recheck_java_trust().is_err(),
            "mutated trust store accepted"
        );
    }
    Ok(())
}

impl NfrtExportPlan {
    /// Prepare a unified schema-4 `NeoForm` transfer for either release or dev projections.
    #[expect(
        clippy::too_many_lines,
        reason = "Bind every source, profile, tool and dependency role before publishing a transfer."
    )]
    pub(crate) fn prepare_development(
        project: &source_projection::nfrt_project_owner::DevelopmentNfrtSourceOwner<'_>,
        dependencies: &Arc<
            source_projection::development_nfrt_dependencies::DevelopmentNfrtDependencies,
        >,
        supplement: &NfrtChildIdentitySupplement,
        selected_java: &ResolvedJava,
        selected_executable_bytes: &[u8],
        invocation_id: &str,
        refresh: bool,
    ) -> Result<Self> {
        ensure!(!refresh, "NFRT exporter refuses refresh before effects");
        validate_invocation_id(invocation_id)?;
        dependencies.recheck_source(project)?;
        let source = dependencies.receipt();
        let child = supplement.receipt();
        let toolchain = supplement.toolchain();
        ensure!(
            child.source_lock_sha256 == source.source_lock_sha256
                && child.original_request_catalog_identity == source.request_catalog_identity
                && child.target_id == source.target_id
                && child.minecraft_version == source.minecraft_version
                && child.recipe_id
                    == format!("sfm:development-native-inputs/{}@1", source.target_id)
                && child.compiler_release == project.target().receipt.java_major
                && child.compiler_release == toolchain.compiler_release
                && child.minimum_tool_jvm == toolchain.minimum_tool_jvm
                && child.original_lock_immutable,
            "NFRT exporter lost exact source/profile/supplement binding"
        );
        let tool_sdk = sdk_transfer(
            selected_java,
            selected_executable_bytes,
            child.minimum_tool_jvm,
        )?;
        let mut children = supplement.source_requests(false)?;
        children.extend(supplement.source_library_requests(false)?);
        let roles =
            super::engine::development_nfrt_dependency_rows(dependencies.effective_profile())?;
        let roots = roles
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                matches!(
                    row.configuration.as_str(),
                    "implementation"
                        | "runtimeOnly"
                        | "gametestImplementation"
                        | "gametestRuntimeOnly"
                )
            })
            .map(|(index, row)| NfrtRuntimeRoot {
                prepared_dependency_index: index,
                original_dependency_index: None,
                configuration: row.configuration.clone(),
                resolved_coordinate: row.resolved_coordinate.clone(),
            })
            .collect();
        let runtime = roles
            .iter()
            .filter(|row| row.configuration == "transitiveRuntime")
            .cloned()
            .collect();
        let mut parent_coordinates = Vec::new();
        for coordinate in once(NFRT.to_owned()).chain(
            toolchain
                .parents
                .iter()
                .map(|parent| parent.coordinate.clone()),
        ) {
            if !parent_coordinates.contains(&coordinate) {
                parent_coordinates.push(coordinate);
            }
        }
        let userdev = toolchain
            .parents
            .iter()
            .find(|parent| parent.coordinate.ends_with(":userdev"))
            .ok_or_else(|| eyre::eyre!("NeoForm target has no exact userdev parent"))?;
        let loader = userdev
            .coordinate
            .strip_suffix(":userdev")
            .ok_or_else(|| eyre::eyre!("Selected userdev parent has no userdev suffix"))?;
        let archives = [format!("{loader}:sources"), format!("{loader}:universal")];
        let version_request = dependencies.version_json_request()?;
        let version_json_url = dependencies
            .artifact_pin(&version_request)?
            .url
            .clone()
            .ok_or_else(|| eyre::eyre!("Selected Minecraft version pin has no URL"))?;
        let original = NfrtRequestCatalog::new(Arc::clone(dependencies));
        let mut originals = Vec::new();
        let mut seen = BTreeSet::new();
        for coordinate in parent_coordinates
            .iter()
            .chain(archives.iter())
            .chain(roles.iter().map(|row| &row.resolved_coordinate))
        {
            if seen.insert(coordinate.clone()) {
                originals.push((
                    format!("original/{coordinate}"),
                    original.coordinate(coordinate, false)?,
                ));
            }
        }
        originals.push((
            "version_json".to_owned(),
            original.exact_url(&version_json_url, false)?,
        ));
        let input = NamedNfrtInvocationInput {
            schema: "sfm:named_nfrt_invocation_input@1".to_owned(),
            invocation_id: invocation_id.to_owned(),
            projection_key: project.project().receipt().projection_key.clone(),
            environment: project.project().receipt().environment.as_str().to_owned(),
            target_id: source.target_id.clone(),
            minecraft_version: source.minecraft_version.clone(),
            recipe_id: child.recipe_id.clone(),
            preparation_identity: project.preparation_identity()?,
            source_lock_sha256: source.source_lock_sha256.clone(),
            original_request_catalog_identity: source.request_catalog_identity.clone(),
            supplement_identity: child.supplement_identity.clone(),
            supplement_sha256: child.supplement_sha256.clone(),
            compiler_release: child.compiler_release,
            minimum_tool_jvm: child.minimum_tool_jvm,
            tool_sdk,
            java_trust_sha256: None,
            // Populated from the authenticated NeoForm config.json during export_supplied_bytes.
            functions: Vec::new(),
            joined_steps_json: Vec::new(),
            ordered_dependency_rows: roles,
            ordered_runtime_roots: roots,
            ordered_transitive_runtime_rows: runtime,
            inputs: Vec::new(),
            required_clean_environment_names: [
                "JAVA_TOOL_OPTIONS",
                "JDK_JAVA_OPTIONS",
                "JDK_JAVAC_OPTIONS",
                "CLASSPATH",
            ]
            .map(str::to_owned)
            .to_vec(),
            fresh_work_root_required: true,
            intermediate_cache_restore: false,
            intermediate_cache_persistence: false,
            launcher_probing: false,
            os_filesystem_attested: false,
            native_execution_enabled: false,
            unresolved_execution_gates: [
                "checked_development_source_and_sdk",
                "owned_immutable_input_snapshots",
                "fresh_retained_host_and_reviewed_child_network",
            ]
            .map(str::to_owned)
            .to_vec(),
        };
        dependencies.recheck_source(project)?;
        Ok(Self {
            input,
            original,
            supplement: supplement.clone(),
            originals,
            children,
            parent_coordinates,
            version_json_url,
        })
    }

    #[must_use]
    pub fn declaration(&self) -> &NamedNfrtInvocationInput {
        &self.input
    }

    pub(crate) fn version_json_url(&self) -> &str {
        &self.version_json_url
    }

    fn check_project_identity(&self, project: &dyn NfrtProjectOwner) -> Result<()> {
        ensure!(
            project.preparation_identity()? == self.input.preparation_identity,
            "NeoForm request plan belongs to another project"
        );
        Ok(())
    }

    /// Acquire only requests already selected by the frozen original recipe,
    /// approved supplement and authenticated Minecraft parent. The callbacks
    /// own bounded transport/cache I/O and must recheck the project immediately
    /// before a cache-miss write/download. This method checks the complete
    /// project at batch boundaries rather than rescanning it per cache read,
    /// and authenticates each result
    /// before using it to select any further request. No host is launched here.
    pub(in crate::jar_build) fn acquire_inputs(
        &self,
        project: &dyn NfrtProjectOwner,
        mut original: impl FnMut(&NfrtArtifactRequest) -> Result<Vec<u8>>,
        mut child: impl FnMut(&NfrtChildRequest) -> Result<Vec<u8>>,
        mut minecraft: impl FnMut(&AuthenticatedMinecraftChild) -> Result<Vec<u8>>,
    ) -> Result<PreparedNfrtInvocationInput> {
        self.original.recheck_source(project)?;
        ensure!(
            project.preparation_identity()? == self.input.preparation_identity,
            "NFRT acquisition plan belongs to another named project context"
        );
        let mut supplied = BTreeMap::new();
        let mut minecraft_children: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut total = 0usize;
        for (key, request) in &self.originals {
            let bytes = original(request)?;
            self.original
                .verify_artifact_bytes(request, &bytes, false)?;
            admit_acquired_input(&mut supplied, key.clone(), bytes, &mut total)?;
        }
        // These coordinates come from verified parent bytes and remain exact
        // original lock requests, never permissive POM/library discovery.
        for (key, request) in self.source_library_requests(project, &supplied)? {
            if supplied.contains_key(&key) {
                continue;
            }
            let bytes = original(&request)?;
            self.original
                .verify_artifact_bytes(&request, &bytes, false)?;
            admit_acquired_input(&mut supplied, key, bytes, &mut total)?;
        }
        for request in &self.children {
            let bytes = child(request)?;
            self.supplement.verify_child_bytes(request, &bytes, false)?;
            admit_acquired_input(
                &mut supplied,
                format!("child/{}", request.coordinate()),
                bytes,
                &mut total,
            )?;
        }
        let authenticated = self.original.authenticate_version_json(
            &self.input.minecraft_version,
            &self.version_json_url,
            &supplied["version_json"],
        )?;
        let mut requests = Vec::new();
        for role in [
            MinecraftCompileDownload::ClientJar,
            MinecraftCompileDownload::ServerJar,
            MinecraftCompileDownload::ClientMappings,
            MinecraftCompileDownload::ServerMappings,
        ] {
            if let Ok(request) = authenticated.download(role) {
                requests.push(request);
            }
        }
        requests.extend(authenticated.libraries());
        for request in requests {
            if let Some(bytes) = minecraft_children.get(request.url()) {
                // Shared URL does not permit differing metadata or identity.
                authenticated.verify_child_bytes(request, bytes)?;
                continue;
            }
            let bytes = minecraft(request)?;
            authenticated.verify_child_bytes(request, &bytes)?;
            admit_acquired_input(
                &mut minecraft_children,
                request.url().to_owned(),
                bytes,
                &mut total,
            )?;
        }
        self.original.recheck_source(project)?;
        self.export_supplied_bytes(project, &supplied, &minecraft_children, false)
    }

    /// Select source-tool libraries from the authenticated original userdev
    /// parent. This does not discover dependencies or authorize acquisition.
    pub(crate) fn source_library_requests(
        &self,
        project: &dyn NfrtProjectOwner,
        supplied: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<(String, NfrtArtifactRequest)>> {
        self.check_project_identity(project)?;
        let parents = self
            .originals
            .iter()
            .filter(|(_, request)| {
                request
                    .resolved_coordinate()
                    .is_some_and(|value| value.ends_with(":userdev"))
            })
            .collect::<Vec<_>>();
        ensure!(
            parents.len() == 1,
            "source library selection requires one exact userdev parent"
        );
        let (key, request) = parents[0];
        let raw = supplied
            .get(key)
            .ok_or_else(|| eyre::eyre!("missing original userdev parent"))?;
        ensure!(
            raw.len() <= 512 * 1024 * 1024,
            "oversized original userdev parent"
        );
        self.original.verify_artifact_bytes(request, raw, false)?;
        let coordinate = request
            .resolved_coordinate()
            .ok_or_else(|| eyre::eyre!("Selected userdev parent has no resolved coordinate"))?;
        self.supplement
            .verify_parent_bytes(coordinate, raw, false)?;
        let bytes = bounded_source_config(raw)?;
        let config: UserdevSourceLibraries = facet_json::from_str(from_utf8(&bytes)?)?;
        let mut library_coordinates = config.libraries;
        let recipe_parents = self
            .originals
            .iter()
            .filter(|(_, request)| {
                request.resolved_coordinate().is_some_and(|value| {
                    value.starts_with("net.neoforged:neoform:") && value.ends_with("@zip")
                })
            })
            .collect::<Vec<_>>();
        ensure!(
            recipe_parents.len() == 1,
            "expected one original NeoForm source parent"
        );
        let (recipe_key, recipe_request) = recipe_parents[0];
        let recipe_raw = supplied
            .get(recipe_key)
            .ok_or_else(|| eyre::eyre!("missing original NeoForm parent"))?;
        self.original
            .verify_artifact_bytes(recipe_request, recipe_raw, false)?;
        self.supplement.verify_parent_bytes(
            recipe_request
                .resolved_coordinate()
                .ok_or_else(|| eyre::eyre!("Selected NeoForm recipe has no resolved coordinate"))?,
            recipe_raw,
            false,
        )?;
        let recipe_bytes = bounded_source_config(recipe_raw)?;
        let recipe: NeoformSourceLibraries = facet_json::from_str(from_utf8(&recipe_bytes)?)?;
        let joined = recipe
            .libraries
            .get("joined")
            .ok_or_else(|| eyre::eyre!("original NeoForm recipe has no joined library list"))?;
        library_coordinates.extend(joined.iter().cloned());
        let minecraft = self.original.authenticate_version_json(
            &self.input.minecraft_version,
            &self.version_json_url,
            supplied
                .get("version_json")
                .ok_or_else(|| eyre::eyre!("missing original version JSON"))?,
        )?;
        let minecraft_library_paths = minecraft
            .libraries()
            .filter_map(|library| library.library_relative_path().map(str::to_owned))
            .collect();
        let approved_libraries =
            approved_recipe_library_coordinates(&self.supplement, &library_coordinates)?;
        select_source_library_requests(
            &self.original,
            library_coordinates,
            &minecraft_library_paths,
            &approved_libraries,
        )
    }

    /// Authenticate a complete exact byte batch and return bounded input JSON.
    ///
    /// All keys/counts are preflighted before copying or parsing payloads.
    /// Original `ContentHash`, approved child full SHA and authenticated parent
    /// SHA1 descendants remain separate authority classes. No acquisition or
    /// machine path can be inferred from this API.
    ///
    /// # Errors
    /// Refuses missing/extra/changed artifacts or parent/child metadata. Source
    /// locks are never rewritten; serialized success is not launch acceptance.
    #[expect(
        clippy::too_many_lines,
        reason = "Preflight every supplied input before publishing the invocation contract."
    )]
    pub fn export_supplied_bytes(
        &self,
        project: &dyn NfrtProjectOwner,
        supplied: &BTreeMap<String, Vec<u8>>,
        minecraft_children: &BTreeMap<String, Vec<u8>>,
        refresh: bool,
    ) -> Result<PreparedNfrtInvocationInput> {
        ensure!(
            !refresh,
            "NFRT exporter refuses refresh before any caller effects"
        );
        ensure!(
            project.preparation_identity()? == self.input.preparation_identity,
            "NFRT export plan belongs to another named project context"
        );
        let mut originals = self.originals.clone();
        for (key, request) in self.source_library_requests(project, supplied)? {
            if !originals.iter().any(|(existing, _)| existing == &key) {
                originals.push((key, request));
            }
        }
        let expected = originals
            .iter()
            .map(|(key, _)| key.clone())
            .chain(
                self.children
                    .iter()
                    .map(|value| format!("child/{}", value.coordinate())),
            )
            .collect::<BTreeSet<_>>();
        ensure!(
            supplied.len() == expected.len()
                && supplied.keys().all(|key| expected.contains(key))
                && supplied.len() + minecraft_children.len() <= MAX_INPUTS,
            "NFRT input batch has missing, extra or oversized request set"
        );
        let total = supplied
            .values()
            .chain(minecraft_children.values())
            .try_fold(0usize, |sum, raw| {
                sum.checked_add(raw.len())
                    .ok_or_else(|| eyre::eyre!("NFRT input batch overflow"))
            })?;
        ensure!(
            total <= MAX_TOTAL_INPUT_BYTES,
            "NFRT input byte batch exceeds bounded total"
        );
        self.original.recheck_source(project)?;
        originals.par_iter().try_for_each(|(key, request)| {
            self.original
                .verify_artifact_bytes(request, &supplied[key], false)
        })?;
        self.parent_coordinates
            .par_iter()
            .try_for_each(|coordinate| -> Result<()> {
                let _ = self.supplement.verify_parent_bytes(
                    coordinate,
                    &supplied[&format!("original/{coordinate}")],
                    false,
                )?;
                Ok(())
            })?;
        self.children.par_iter().try_for_each(|request| {
            self.supplement.verify_child_bytes(
                request,
                &supplied[&format!("child/{}", request.coordinate())],
                false,
            )
        })?;
        let authenticated = self.original.authenticate_version_json(
            &self.input.minecraft_version,
            &self.version_json_url,
            &supplied["version_json"],
        )?;
        let mut selected_minecraft = Vec::new();
        for role in [
            MinecraftCompileDownload::ClientJar,
            MinecraftCompileDownload::ServerJar,
            MinecraftCompileDownload::ClientMappings,
            MinecraftCompileDownload::ServerMappings,
        ] {
            if let Ok(request) = authenticated.download(role) {
                selected_minecraft.push(request);
            }
        }
        selected_minecraft.extend(authenticated.libraries());
        let expected_children = selected_minecraft
            .iter()
            .map(|value| value.url())
            .collect::<BTreeSet<_>>();
        ensure!(
            minecraft_children.len() == expected_children.len()
                && minecraft_children
                    .keys()
                    .all(|key| expected_children.contains(key.as_str())),
            "Minecraft child batch differs from the exact authenticated version JSON"
        );
        selected_minecraft.par_iter().try_for_each(|request| {
            authenticated.verify_child_bytes(request, &minecraft_children[request.url()])
        })?;
        let mut receipt = self.input.clone();
        let (functions, joined_steps_json) = self.extract_neoform_config(supplied)?;
        receipt.functions = functions;
        receipt.joined_steps_json = joined_steps_json;

        let mut pending_snapshots =
            Vec::with_capacity(originals.len() + self.children.len() + selected_minecraft.len());
        for (key, request) in &originals {
            pending_snapshots.push((
                key.clone(),
                request.resolved_coordinate().map(str::to_owned),
                request.exact_transport_url().map(str::to_owned),
                NfrtArtifactRequest::ORIGIN,
                request.original_content_hash(),
                supplied[key].as_slice(),
            ));
        }
        for request in &self.children {
            let key = format!("child/{}", request.coordinate());
            pending_snapshots.push((
                key.clone(),
                Some(request.coordinate().to_owned()),
                Some(request.exact_url().to_owned()),
                "approved_nfrt_child",
                format!("sha256:{}", request.sha256()),
                supplied[&key].as_slice(),
            ));
        }
        for request in selected_minecraft {
            let key = format!(
                "minecraft/{}",
                request.library_relative_path().unwrap_or(request.url())
            );
            pending_snapshots.push((
                key,
                None,
                Some(request.url().to_owned()),
                "authenticated_minecraft_child",
                request.expected_hash().to_string(),
                minecraft_children[request.url()].as_slice(),
            ));
        }
        let built: Vec<Result<(NfrtInputSnapshotExport, Arc<[u8]>)>> = pending_snapshots
            .into_par_iter()
            .enumerate()
            .map(
                |(index, (key, coordinate, exact_url, origin, original_identity, raw))| {
                    build_snapshot(
                        index,
                        key,
                        coordinate,
                        exact_url,
                        origin,
                        original_identity,
                        raw,
                    )
                },
            )
            .collect();
        let mut snapshots = Vec::with_capacity(built.len());
        for item in built {
            let (export, copied) = item?;
            receipt.inputs.push(export);
            snapshots.push(copied);
        }
        let serialized = facet_json::to_string(&receipt)?;
        ensure!(
            serialized.len() <= MAX_CONTRACT_BYTES,
            "NFRT serialized input contract exceeds bounded bytes"
        );
        Ok(PreparedNfrtInvocationInput {
            receipt,
            snapshots,
            serialized,
            source_pin_origin: NfrtArtifactRequest::ORIGIN,
            host: MinecraftToolchainEnvironment::default(),
            java_trust: None,
        })
    }

    fn extract_neoform_config(
        &self,
        supplied: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(Vec<NfrtFunctionExport>, Vec<String>)> {
        let recipe_parents = self
            .originals
            .iter()
            .filter(|(_, request)| {
                request.resolved_coordinate().is_some_and(|value| {
                    value.starts_with("net.neoforged:neoform:") && value.ends_with("@zip")
                })
            })
            .collect::<Vec<_>>();
        ensure!(
            recipe_parents.len() == 1,
            "expected one original NeoForm source parent"
        );
        let (recipe_key, _) = recipe_parents[0];
        let recipe_raw = supplied
            .get(recipe_key)
            .ok_or_else(|| eyre::eyre!("missing original NeoForm parent"))?;
        let config_bytes = bounded_source_config(recipe_raw)?;
        parse_neoform_recipe_config(&config_bytes, &self.supplement)
    }
}

fn parse_neoform_recipe_config(
    config_bytes: &[u8],
    supplement: &NfrtChildIdentitySupplement,
) -> Result<(Vec<NfrtFunctionExport>, Vec<String>)> {
    let config: NeoformRecipeConfig = facet_json::from_str(from_utf8(config_bytes)?)?;
    let joined = config
        .steps
        .get("joined")
        .ok_or_else(|| eyre::eyre!("NeoForm config.json has no joined step list"))?;
    let joined_steps_json = joined
        .iter()
        .map(facet_json::to_string)
        .collect::<StdResult<Vec<_>, _>>()?;
    let functions = function_exports(&config.functions, supplement)?;
    Ok((functions, joined_steps_json))
}

/// Resolve the complete bounded closure before acquisition. Report all missing
/// identities together, without substituting another version or classifier.
fn approved_recipe_library_coordinates(
    supplement: &NfrtChildIdentitySupplement,
    library_coordinates: &[String],
) -> Result<BTreeSet<String>> {
    let approved = supplement
        .source_library_requests(false)?
        .iter()
        .map(|request| request.coordinate().to_owned())
        .collect::<BTreeSet<_>>();
    let declared = library_coordinates
        .iter()
        .map(|actual| actual.strip_suffix("@jar").unwrap_or(actual))
        .collect::<BTreeSet<_>>();
    ensure!(
        approved
            .iter()
            .all(|coordinate| declared.contains(coordinate.as_str())),
        "approved source library is absent from authenticated original recipe"
    );
    Ok(approved)
}

fn select_source_library_requests(
    original: &NfrtRequestCatalog,
    library_coordinates: Vec<String>,
    minecraft_library_paths: &BTreeSet<String>,
    approved_libraries: &BTreeSet<String>,
) -> Result<Vec<(String, NfrtArtifactRequest)>> {
    ensure!(
        library_coordinates.len() <= 4096,
        "oversized userdev source library list"
    );
    let mut seen = BTreeSet::new();
    let mut resolved_keys = BTreeSet::new();
    let mut requests = Vec::new();
    let mut missing = Vec::new();
    for coordinate in library_coordinates {
        ensure!(
            !coordinate.is_empty() && coordinate.len() <= 4096,
            "invalid source library"
        );
        // Only the explicitly equivalent default JAR suffix is normalized.
        let coordinate = coordinate.strip_suffix("@jar").unwrap_or(&coordinate);
        if !seen.insert(coordinate.to_owned()) {
            continue;
        }
        if approved_libraries.contains(coordinate) {
            continue;
        }
        let Ok(request) = original.coordinate(coordinate, false) else {
            let parts = coordinate.split(':').collect::<Vec<_>>();
            if parts.len() == 3 {
                let relative = format!(
                    "{}/{}/{}/{}-{}.jar",
                    parts[0].replace('.', "/"),
                    parts[1],
                    parts[2],
                    parts[1],
                    parts[2]
                );
                if minecraft_library_paths.contains(&relative) {
                    continue;
                }
            }
            missing.push(coordinate.to_owned());
            continue;
        };
        let resolved = request
            .resolved_coordinate()
            .ok_or_else(|| eyre::eyre!("source library has no resolved coordinate"))?;
        let key = format!("original/{resolved}");
        ensure!(
            resolved_keys.insert(key.clone()),
            "duplicate resolved userdev source library"
        );
        requests.push((key, request));
    }
    ensure!(
        missing.is_empty(),
        "{} source libraries are outside the frozen eager request catalog (first 16: {}); no dynamic discovery or unpinned fallback is permitted",
        missing.len(),
        missing
            .iter()
            .take(16)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(requests)
}

fn admit_acquired_input(
    inputs: &mut BTreeMap<String, Vec<u8>>,
    key: String,
    bytes: Vec<u8>,
    total: &mut usize,
) -> Result<()> {
    ensure!(
        inputs.len() < MAX_INPUTS,
        "NFRT acquired request set exceeds bound"
    );
    let next = total
        .checked_add(bytes.len())
        .ok_or_else(|| eyre::eyre!("NFRT acquired byte total overflow"))?;
    ensure!(
        next <= MAX_TOTAL_INPUT_BYTES,
        "NFRT acquired input bytes exceed bound"
    );
    ensure!(
        !inputs.contains_key(&key),
        "NFRT acquisition repeated a request key"
    );
    inputs.insert(key, bytes);
    *total = next;
    Ok(())
}

pub(crate) fn bounded_source_config(raw: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        raw.len() <= 512 * 1024 * 1024,
        "unbounded source parent ZIP"
    );
    let mut archive = zip::ZipArchive::new(Cursor::new(raw))?;
    ensure!(archive.len() <= 65536, "unbounded source parent directory");
    let mut matches = 0;
    for index in 0..archive.len() {
        if archive.by_index(index)?.name() == "config.json" {
            matches += 1;
        }
    }
    ensure!(matches == 1, "source config missing or duplicated");
    let entry = archive.by_name("config.json")?;
    ensure!(
        !entry.is_dir() && entry.size() <= 4 * 1024 * 1024,
        "unbounded source config"
    );
    let mut bytes = Vec::new();
    entry.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 4 * 1024 * 1024,
        "source config exceeds bound"
    );
    Ok(bytes)
}

fn build_snapshot(
    index: usize,
    key: String,
    coordinate: Option<String>,
    exact_url: Option<String>,
    origin: &str,
    original_identity: String,
    raw: &[u8],
) -> Result<(NfrtInputSnapshotExport, Arc<[u8]>)> {
    ensure!(!raw.is_empty(), "NFRT transfer snapshot is empty");
    let copied: Arc<[u8]> = Arc::from(raw);
    let digest = sha256(&copied);
    let snapshot_relative_path = original_snapshot_path(index, coordinate.as_deref());
    Ok((
        NfrtInputSnapshotExport {
            request_key: key,
            coordinate,
            exact_url,
            origin: origin.to_owned(),
            original_identity,
            snapshot_relative_path,
            bytes: copied.len(),
            full_sha256: digest,
        },
        copied,
    ))
}

/// `PatchActionFactory` passes the parent filename to `DiffPatch`, which infers
/// archive format from its suffix. Vineflower also loads its embedded plugins
/// only when its own code-source filename ends in `.jar`.
pub(crate) fn original_snapshot_path(index: usize, coordinate: Option<&str>) -> String {
    let extension = match coordinate {
        Some(value) if value.starts_with("net.neoforged:neoform:") && value.ends_with("@zip") => {
            "zip"
        }
        Some(value) if value.ends_with(":userdev") => "jar",
        Some(value)
            if value.starts_with("org.vineflower:vineflower:")
                && (!value.contains('@') || value.ends_with("@jar")) =>
        {
            "jar"
        }
        _ => "bin",
    };
    format!("inputs/artifacts/{index:04}.{extension}")
}

#[cfg(test)]
mod original_snapshot_path_tests {
    use super::original_snapshot_path;
    #[test]
    fn preserves_original_patch_parent_and_vineflower_plugin_archive_suffixes() {
        for (coordinate, extension) in [
            (
                Some("net.neoforged:neoform:1.20.2-20230921.100330@zip"),
                "zip",
            ),
            (Some("net.neoforged:neoforge:20.2.93:userdev"), "jar"),
            (Some("net.neoforged:neoforge:20.2.93:sources"), "bin"),
            (Some("org.vineflower:vineflower:1.10.1"), "jar"),
            (Some("org.vineflower:vineflower:1.10.1@jar"), "jar"),
            (Some("org.vineflower:vineflower:1.10.1@zip"), "bin"),
            (Some("org.vineflower:other:1.10.1"), "bin"),
            (Some("other:archive:1@zip"), "bin"),
            (None, "bin"),
        ] {
            assert_eq!(
                original_snapshot_path(7, coordinate),
                format!("inputs/artifacts/0007.{extension}")
            );
        }
    }
}

fn sdk_transfer(java: &ResolvedJava, raw: &[u8], minimum: u16) -> Result<NfrtToolSdkTransfer> {
    ensure!(
        java.major_version >= u32::from(minimum)
            && !raw.is_empty()
            && raw.len() <= 64 * 1024 * 1024,
        "selected tool JVM is too old or executable bytes are unavailable/oversized"
    );
    ensure!(
        !java.selection.is_empty()
            && java.selection.len() <= 512
            && java.pin_url.is_some() == java.pin_sha512.is_some(),
        "selected tool SDK identity is incomplete"
    );
    if let Some(pin) = &java.pin_sha512 {
        ensure!(
            pin.len() == 128
                && pin
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "selected SDK archive identity is not full lowercase SHA512"
        );
    }
    Ok(NfrtToolSdkTransfer {
        major: java.major_version,
        // ResolvedJava.selection may contain an incidental machine path. Keep
        // only a portable category; exact executable/archive hashes carry the
        // transfer identity independently of that diagnostic text.
        selection: if java.pin_sha512.is_some() {
            "selected_pinned_archive"
        } else if java.home.is_some() {
            "selected_local_sdk"
        } else {
            "selected_java_executable"
        }
        .to_owned(),
        original_archive_url: java.pin_url.clone(),
        original_archive_sha512: java.pin_sha512.clone(),
        supplied_executable_bytes: raw.len(),
        supplied_executable_sha256: sha256(raw),
        actual_sdk_rechecked: false,
    })
}

fn function_exports(
    declared: &BTreeMap<String, ReviewedFunction>,
    supplement: &NfrtChildIdentitySupplement,
) -> Result<Vec<NfrtFunctionExport>> {
    let expected = &supplement.toolchain().function_classpaths;
    ensure!(
        declared.len() == expected.len(),
        "NeoForm function inventory count differs from lockfile toolchain"
    );
    expected
        .iter()
        .map(|entry| {
            let function = declared.get(&entry.node).ok_or_else(|| {
                eyre::eyre!("NeoForm config.json missing function {}", entry.node)
            })?;
            let classpath = match (&function.version, &function.classpath) {
                (Some(version), None) => vec![version.clone()],
                (None, Some(classpath)) => classpath.clone(),
                _ => {
                    eyre::bail!("ambiguous NeoForm function classpath");
                }
            };
            supplement.function_requests(&entry.node, &classpath, false)?;
            ensure!(
                function.args.len() <= 512
                    && function.jvmargs.len() <= 128
                    && function
                        .args
                        .iter()
                        .chain(&function.jvmargs)
                        .all(|arg| arg.len() <= 16 * 1024 && !arg.contains('\0')),
                "NeoForm tool argument arrays exceed bounded contract"
            );
            Ok(NfrtFunctionExport {
                node: entry.node.clone(),
                classpath,
                args: function.args.clone(),
                jvm_args: function.jvmargs.clone(),
                main_class: function.main_class.clone(),
                original_repository: function.repo.clone(),
                original_java_version: function.java_version,
            })
        })
        .collect()
}

fn validate_invocation_id(value: &str) -> Result<()> {
    ensure!(
        !value.is_empty()
            && value.len() <= 128
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "unsafe or missing fresh invocation identity"
    );
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
    use crate::source_projection::development_nfrt_dependencies::DevelopmentNfrtDependencies;
    use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
    use crate::source_projection::nfrt_project_owner::DevelopmentNfrtSourceOwner;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;

    pub(in crate::jar_build) fn project_fixture(
        target: &str,
        environment: &str,
    ) -> Result<(Fixture, CatalogOwnedProject)> {
        let mut fixture = Fixture::new_for_target(target);
        let raw = projected_test_lock(target, 4);
        fixture.set_project_file_for(
            target,
            "sfm-toolchain.lock.json",
            "sfm-toolchain.lock.json",
            raw,
            false,
        )?;
        let slot = SUPPORTED_TARGETS
            .iter()
            .position(|(id, _)| *id == target)
            .ok_or_else(|| eyre::eyre!("fixture target missing"))?;
        let key = Fixture::key(slot, environment);
        fixture.publish(&key);
        let project = fixture.collect(&key)?.check_current()?;
        Ok((fixture, project))
    }

    fn selected_java(major: u32) -> ResolvedJava {
        ResolvedJava {
            executable: "synthetic-java-not-opened".into(),
            home: None,
            version_output: "fixture".to_owned(),
            major_version: major,
            selection: "fixture-no-runtime-attestation".to_owned(),
            pin_url: None,
            pin_sha512: None,
        }
    }

    #[test]
    fn neoform_config_json_yields_exact_functions_and_joined_steps() -> Result<()> {
        let (_fixture, project) = project_fixture("26.1.2", "release")?;
        let owner = DevelopmentNfrtSourceOwner::from_checked(&project, NATIVE_DEPENDENCY_PROFILE)?;
        let dependencies = Arc::new(DevelopmentNfrtDependencies::from_checked(&owner, false)?);
        let supplement = NfrtChildIdentitySupplement::from_development(dependencies, false)?;
        let config_json = include_bytes!("../../tests/fixtures/neoform/26.1.2-1-config.json");
        let (functions, joined_steps) = parse_neoform_recipe_config(config_json, &supplement)?;
        assert_eq!(
            functions
                .iter()
                .map(|f| f.node.as_str())
                .collect::<Vec<_>>(),
            ["preProcessJar", "decompile"]
        );
        let decompile = &functions[1];
        assert_eq!(
            decompile.classpath,
            [
                "org.vineflower:vineflower:1.11.2",
                "net.neoforged:vineflower-plugins:0.1.5"
            ]
        );
        assert!(decompile.args.contains(&"--indent-string=    ".to_owned()));
        assert_eq!(decompile.jvm_args, ["-Xmx4g"]);
        assert_eq!(joined_steps.len(), 8);
        Ok(())
    }

    #[test]
    fn selected_sdk_byte_binding_does_not_claim_runtime_attestation() -> Result<()> {
        ensure!(
            sdk_transfer(&selected_java(17), b"java", 21).is_err(),
            "too-old tool JVM accepted"
        );
        let first = sdk_transfer(&selected_java(21), b"java-a", 21)?;
        let second = sdk_transfer(&selected_java(21), b"java-b", 21)?;
        ensure!(
            !first.actual_sdk_rechecked
                && first.supplied_executable_sha256 != second.supplied_executable_sha256,
            "SDK transfer lost exact supplied bytes or claimed actual SDK proof"
        );
        let mut partial = selected_java(21);
        partial.pin_url = Some("https://example.invalid/sdk.zip".to_owned());
        ensure!(
            sdk_transfer(&partial, b"java", 21).is_err(),
            "partial pin identity accepted"
        );
        Ok(())
    }

    #[test]
    fn source_library_closure_reports_all_exact_gaps_without_version_fallback() -> Result<()> {
        let (_fixture, project) = project_fixture("1.20.3", "release")?;
        let owner = DevelopmentNfrtSourceOwner::from_checked(&project, NATIVE_DEPENDENCY_PROFILE)?;
        let dependencies = Arc::new(DevelopmentNfrtDependencies::from_checked(&owner, false)?);
        let paths =
            BTreeSet::from(["ca/weblite/java-objc-bridge/1.1/java-objc-bridge-1.1.jar".to_owned()]);
        let known = "net.neoforged:mergetool:2.0.0:api";
        let supplement =
            NfrtChildIdentitySupplement::from_development(Arc::clone(&dependencies), false)?;
        let catalog = NfrtRequestCatalog::new(Arc::clone(&dependencies));
        let original = &catalog;
        assert_recipe_library_evidence(&supplement)?;
        let no_supplement = BTreeSet::new();
        let selected = select_source_library_requests(
            original,
            vec![
                known.to_owned(),
                format!("{known}@jar"),
                "ca.weblite:java-objc-bridge:1.1".to_owned(),
            ],
            &paths,
            &no_supplement,
        )?;
        ensure!(
            selected.len() == 1 && selected[0].0 == format!("original/{known}"),
            "exact known library or duplicate normalization changed"
        );
        let error = select_source_library_requests(
            original,
            vec![
                known.to_owned(),
                "net.neoforged:mergetool:2.0.2:api".to_owned(),
                "org.jetbrains:annotations:24.1.0".to_owned(),
                "net.neoforged:mergetool:2.0.2:api@jar".to_owned(),
            ],
            &paths,
            &no_supplement,
        )
        .expect_err("missing exact identities must not resolve to locked older versions")
        .to_string();
        ensure!(
            error.contains("2 source libraries")
                && error.contains("net.neoforged:mergetool:2.0.2:api")
                && error.contains("org.jetbrains:annotations:24.1.0"),
            "complete closure gap diagnostic missing: {error}"
        );
        let approved = BTreeSet::from([
            "net.neoforged:mergetool:2.0.2:api".to_owned(),
            "org.jetbrains:annotations:24.1.0".to_owned(),
        ]);
        let selected = select_source_library_requests(
            original,
            vec![
                known.to_owned(),
                "net.neoforged:mergetool:2.0.2:api".to_owned(),
                "org.jetbrains:annotations:24.1.0@jar".to_owned(),
            ],
            &paths,
            &approved,
        )?;
        ensure!(
            selected.len() == 1 && selected[0].0 == format!("original/{known}"),
            "separate approved-library requests lost original lock identity"
        );
        for (coordinate, supplemental, message) in [
            (
                "net.neoforged:mergetool:2.0.3:api".to_owned(),
                &approved,
                "unapproved library version accepted",
            ),
            (
                "ca.weblite:java-objc-bridge:1.2".to_owned(),
                &no_supplement,
                "manifest path accepted another version",
            ),
            (
                "ca.weblite:java-objc-bridge:1.1:api".to_owned(),
                &no_supplement,
                "manifest path accepted another classifier",
            ),
            (
                format!("{known}@zip"),
                &no_supplement,
                "non-JAR suffix silently normalized",
            ),
        ] {
            ensure!(
                select_source_library_requests(original, vec![coordinate], &paths, supplemental)
                    .is_err(),
                "{message}"
            );
        }
        Ok(())
    }

    fn assert_recipe_library_evidence(supplement: &NfrtChildIdentitySupplement) -> Result<()> {
        ensure!(
            approved_recipe_library_coordinates(
                supplement,
                &["net.neoforged:mergetool:2.0.2:api".to_owned()]
            )
            .is_err(),
            "partial original recipe source-library evidence accepted"
        );
        ensure!(
            approved_recipe_library_coordinates(
                supplement,
                &[
                    "net.neoforged:mergetool:2.0.2:api".to_owned(),
                    "org.jetbrains:annotations:24.1.0@jar".to_owned()
                ]
            )?
            .len()
                == 2,
            "exact original recipe library evidence rejected"
        );
        Ok(())
    }

    #[test]
    fn pure_snapshots_use_only_generated_relative_names_and_bound_full_hashes() -> Result<()> {
        for invalid in ["", "../outside", "with space", "a/b", "C:drive"] {
            ensure!(
                validate_invocation_id(invalid).is_err(),
                "unsafe invocation identity accepted"
            );
        }
        validate_invocation_id("fresh-test-123")?;
        let first: Arc<[u8]> = Arc::from(&b"original bytes"[..]);
        let digest = sha256(&first);
        ensure!(
            digest == sha256(b"original bytes"),
            "memory copy byte identity changed"
        );
        Ok(())
    }

    #[test]
    fn six_neoform_targets_prepare_across_release_and_dev_environments() -> Result<()> {
        use rayon::prelude::*;
        let results = ["1.20.2", "1.20.3", "1.20.4", "1.21.0", "1.21.1", "26.1.2"]
            .into_par_iter()
            .map(|target| -> Result<_> {
                let mut contexts = BTreeSet::new();
                for environment in ["release", "dev"] {
                    let (_fixture, project) = project_fixture(target, environment)?;
                    let owner = DevelopmentNfrtSourceOwner::from_checked(
                        &project,
                        NATIVE_DEPENDENCY_PROFILE,
                    )?;
                    let dependencies =
                        Arc::new(DevelopmentNfrtDependencies::from_checked(&owner, false)?);
                    let original_raw = dependencies.raw_source_lock_bytes().to_vec();
                    let supplement = NfrtChildIdentitySupplement::from_development(
                        Arc::clone(&dependencies),
                        false,
                    )?;
                    let tool_major = u32::from(supplement.receipt().minimum_tool_jvm);
                    let plan = NfrtExportPlan::prepare_development(
                        &owner,
                        &dependencies,
                        &supplement,
                        &selected_java(tool_major),
                        b"fixture-executable",
                        "fresh-fixture",
                        false,
                    )?;
                    let receipt = plan.declaration();
                    ensure!(
                        receipt.environment == environment
                            && receipt.target_id == target
                            && receipt.fresh_work_root_required
                            && !receipt.native_execution_enabled
                            && !receipt.os_filesystem_attested
                            && plan.parent_coordinates.len() == 3,
                        "export declaration altered context/order or execution boundary"
                    );
                    ensure!(
                        contexts.insert(receipt.preparation_identity.clone()),
                        "context identity reused"
                    );
                    ensure!(
                        plan.export_supplied_bytes(
                            &owner,
                            &BTreeMap::new(),
                            &BTreeMap::new(),
                            false
                        )
                        .is_err(),
                        "missing byte batch accepted"
                    );
                    ensure!(
                        NfrtExportPlan::prepare_development(
                            &owner,
                            &dependencies,
                            &supplement,
                            &selected_java(tool_major),
                            b"fixture-executable",
                            "fresh",
                            true
                        )
                        .is_err(),
                        "refresh accepted"
                    );
                    ensure!(
                        dependencies.raw_source_lock_bytes() == original_raw,
                        "exporter mutated original lock"
                    );
                }
                Ok(contexts)
            })
            .collect::<Result<Vec<_>>>()?;
        let mut contexts = BTreeSet::new();
        for target_contexts in results {
            for identity in target_contexts {
                ensure!(contexts.insert(identity), "context identity reused");
            }
        }
        ensure!(contexts.len() == 12, "context matrix changed");
        Ok(())
    }
}

#[cfg(all(test, windows))]
#[path = "local_dependency_contention_tests.rs"]
mod local_dependency_contention_tests;

#[cfg(all(test, target_os = "linux"))]
#[path = "local_dependency_linux_tests.rs"]
pub(super) mod local_dependency_linux_tests;
