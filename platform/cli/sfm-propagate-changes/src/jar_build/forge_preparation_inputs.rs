//! Invocation-local actual-input authority for ordinary development Forge preparation.
//!
//! This key excludes unrelated SFM source bodies and the broad projection receipt.
//! It records local actual-byte evidence, not released or historical reconstruction.

use crate::jar_build;
use std::env;
use std::ffi::OsString;
use std::slice::from_ref;
#[path = "forge_preparation_capture.rs"]
mod capture;
#[cfg(windows)]
#[path = "held_forge_preparation_input.rs"]
mod held_input;
#[cfg(target_os = "linux")]
#[path = "linux_forge_input.rs"]
mod held_input;
#[path = "forge_preparation_input_request.rs"]
mod input_request;
#[path = "dependency_remap_artifact_inputs.rs"]
mod remap_artifact;
#[cfg(all(test, windows))]
#[path = "dependency_remap_common_inputs_tests.rs"]
mod remap_tests;

pub(in crate::jar_build::engine) use remap_artifact::DependencyRemapArtifactInputs;
#[cfg(all(test, target_os = "linux"))]
#[path = "linux_forge_inputs_tests.rs"]
mod linux_tests;
#[cfg(all(test, windows))]
#[path = "forge_preparation_inputs_tests.rs"]
mod tests;

use super::super::ArtifactId;
use super::super::ArtifactPlan;
use super::super::BuildProjectIdentity;
use super::super::ContentHash;
use super::super::ContentHashAlgorithm;
use super::super::ExecutionContext;
use super::super::LoaderToolchainKind;
use super::super::SPECIALSOURCE_REVIEWED_COORDINATE;
use super::super::SPECIALSOURCE_REVIEWED_HASH;
use super::super::SPECIALSOURCE_REVIEWED_MAIN;
use super::super::acquire_authenticated_child;
use super::super::authenticated_minecraft_inputs;
use super::super::read_main_class;
use super::super::read_named_authenticated_file;
use super::super::resolve_current_minecraft_libraries;
use super::super::resolved_artifact_hash;
use super::super::verify_named_download_bytes;
use super::super::verify_named_sdk_identity;
use crate::jar_build::local_dependency_image::LocalDependencyImage;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::source_projection::core_input_leases::DirectoryLeases;
#[cfg(windows)]
use crate::source_projection::core_input_leases::MAX_DIRECTORY_LEASES;
#[cfg(target_os = "linux")]
const MAX_DIRECTORY_LEASES: usize = 16_384;
use crate::source_projection::provenance::sha256;
use capture::ForgePreparationCapture;
use eyre::Result;
use eyre::ensure;
use held_input::HeldForgePreparationInput;
use input_request::ForgePreparationInputRequest;
use reqwest::blocking::Client;
use sha2::Digest as _;
use sha2::Sha256;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

const MAX_INPUT_FILES: usize = 4096;
const MAX_INPUT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_SMALL_BYTES: u64 = 16 * 1024 * 1024;
const AT_OUTPUT: &str = "src/main/resources/META-INF/accesstransformer.cfg";

pub(in crate::jar_build::engine) struct ForgePreparationInputs {
    fingerprint: String,
    kind: String,
    sdk_identity: String,
    sdk_image: Option<Arc<LocalDependencyImage>>,
    files: Vec<HeldForgePreparationInput>,
    directories: DirectoryLeases,
    // Mutually exclusive bounded role bytes: Forge AT or the remap mapping.
    at: Option<Vec<u8>>,
    #[cfg(target_os = "linux")]
    trust: Option<std::sync::Arc<crate::jar_build::java_trust::JavaTrust>>,
    #[cfg(target_os = "linux")]
    trust_identity: String,
}

impl ForgePreparationInputs {
    #[cfg(all(test, target_os = "linux"))]
    pub(in crate::jar_build::engine) fn performance_fixture(
        context: &ExecutionContext<'_>,
        kind: &str,
        extra: &Path,
    ) -> Result<Self> {
        let trust = context
            .plan
            .java_trust
            .for_major(context.plan.java.major_version)?;
        let trust_identity = trust.as_deref().map_or_else(
            || "jdk-default".to_owned(),
            crate::jar_build::java_trust::JavaTrust::identity,
        );
        let mut owner = Self {
            fingerprint: format!("sha256:{}", "a".repeat(64)),
            kind: kind.to_owned(),
            sdk_identity: context.plan.java.execution_identity.clone().unwrap(),
            sdk_image: None,
            files: Vec::new(),
            directories: DirectoryLeases::default(),
            at: Some(b"fixture mapping".to_vec()),
            trust,
            trust_identity,
        };
        ensure!(
            owner.capture_sdk(context)?,
            "benchmark SDK authority unavailable"
        );
        let (project, expected) = selected_project(context).unwrap();
        ensure!(
            owner.capture_lock(context, project, expected)?,
            "benchmark lock authority unavailable"
        );
        ensure!(
            owner
                .capture_one(
                    context,
                    &ForgePreparationInputRequest::new(
                        "benchmark:tool-or-mapping",
                        extra.to_path_buf()
                    )
                )?
                .is_some(),
            "benchmark role unavailable"
        );
        owner.recheck(context)?;
        Ok(owner)
    }
    pub(super) fn prepare(context: &ExecutionContext<'_>, kind: &str) -> Result<Option<Self>> {
        ensure!(
            matches!(kind, "mcp" | "forge"),
            "Unknown Forge preparation kind"
        );
        let Some((mut owner, mut hash)) = Self::prepare_common(context, kind)? else {
            return Ok(None);
        };
        // Acquire pinned child files before holding their version directory read-only.
        // Windows forbids rename/hard-link publication into a held directory.
        let Some(parent) = Self::parent_before_directory_lease(context)? else {
            return Ok(None);
        };
        Self::prefetch_downloads(context, kind, &parent)?;
        let Some(parent) = owner.capture_version(context)? else {
            return Ok(None);
        };
        if !owner.capture_producer_inputs(context, kind, &parent)? {
            return Ok(None);
        }
        if kind == "forge" {
            let (project, _) = selected_project(context)
                .ok_or_else(|| eyre::eyre!("Forge preparation lost its checked owner"))?;
            if !owner.capture_at(context, project, &mut hash)? {
                return Ok(None);
            }
        }
        Ok(Some(owner.finish(context, hash)?))
    }

    fn prepare_common(
        context: &ExecutionContext<'_>,
        kind: &str,
    ) -> Result<Option<(Self, Sha256)>> {
        let Some((project, lock_sha256)) = selected_project(context) else {
            return Ok(None);
        };
        if !supported(context) || !clean_environment(&context.plan.host) {
            return Ok(None);
        }
        let Some(sdk_identity) = &context.plan.java.execution_identity else {
            return Ok(None);
        };
        context.bail_if_cancelled()?;
        context
            .plan
            .require_strict("ordinary Forge preparation authority")?;
        context.plan.recheck_named_inputs()?;
        verify_named_sdk_identity(&context.plan.java)?;
        #[cfg(target_os = "linux")]
        let trust = context
            .plan
            .java_trust
            .for_major(context.plan.java.major_version)?;
        #[cfg(target_os = "linux")]
        let trust_identity = trust.as_deref().map_or_else(
            || "jdk-default".to_owned(),
            crate::jar_build::java_trust::JavaTrust::identity,
        );
        let mut owner = Self {
            fingerprint: String::new(),
            kind: kind.to_owned(),
            sdk_identity: sdk_identity.clone(),
            sdk_image: None,
            files: Vec::new(),
            directories: DirectoryLeases::default(),
            at: None,
            #[cfg(target_os = "linux")]
            trust,
            #[cfg(target_os = "linux")]
            trust_identity,
        };
        if !owner.capture_sdk(context)? {
            return Ok(None);
        }
        let mut hash = Sha256::new();
        recipe_basis(
            &mut hash,
            kind,
            context.plan.minecraft_version.as_str(),
            &context.plan.loader_toolchain.base_coordinate,
            context.plan.java_release,
            context
                .plan
                .properties
                .get("mapping_channel")
                .map(String::as_str),
            context
                .plan
                .properties
                .get("mapping_version")
                .map(String::as_str),
        )?;
        if !owner.capture_lock(context, project, lock_sha256)? {
            return Ok(None);
        }
        Ok(Some((owner, hash)))
    }

    pub(in crate::jar_build::engine) fn prepare_remap(
        context: &ExecutionContext<'_>,
        mapping_path: &Path,
    ) -> Result<Option<Self>> {
        let Some((project, _)) = selected_project(context) else {
            return Ok(None);
        };
        #[cfg(target_os = "linux")]
        let _ = project;
        // Strict owners can install a read pool and steal a second producer
        // while a key lock is held. Keep their original route and all checks.
        #[cfg(windows)]
        if !project.uses_invocation_source_checks() {
            tracing::info!(
                reason = "independent_source_checks",
                "dependency_remap_cache_declined"
            );
            return Ok(None);
        }
        let expected = context.forge_mapping_path("srg_to_official.tsrg")?;
        if !jar_build::build_snapshot_receipt::same_path_spelling(mapping_path, &expected) {
            return Ok(None);
        }
        let Some((mut owner, hash)) = Self::prepare_common(context, "remap")? else {
            return Ok(None);
        };
        let tool = context.artifact(ArtifactId::from("tool-specialsource"))?;
        let reviewed =
            ContentHash::parse(SPECIALSOURCE_REVIEWED_HASH).map_err(|error| eyre::eyre!(error))?;
        if tool.coordinate.as_deref() != Some(SPECIALSOURCE_REVIEWED_COORDINATE)
            || resolved_artifact_hash(tool)? != reviewed
        {
            tracing::info!(
                reason = "unreviewed_specialsource",
                "dependency_remap_cache_declined"
            );
            return Ok(None);
        }
        let mut request = artifact_request(context, tool)?;
        request.expected.push(reviewed);
        if owner.capture_one(context, &request)?.is_none() {
            return Ok(None);
        }
        if !reviewed_remap_identity(
            tool.coordinate.as_deref(),
            &resolved_artifact_hash(tool)?,
            &read_main_class(&tool.cache_path)?,
        ) {
            return Ok(None);
        }
        let request =
            ForgePreparationInputRequest::new("dependency-remap:mapping", mapping_path.to_owned())
                .retained(MAX_SMALL_BYTES);
        let Some(raw) = owner.capture_one(context, &request)? else {
            return Ok(None);
        };
        owner.at = Some(raw);
        Ok(Some(owner.finish(context, hash)?))
    }

    fn finish(mut self, context: &ExecutionContext<'_>, hash: Sha256) -> Result<Self> {
        self.recheck(context)?;
        #[cfg(target_os = "linux")]
        let mut hash = hash;
        #[cfg(target_os = "linux")]
        append(&mut hash, self.trust_identity.as_bytes());
        self.fingerprint = finish_fingerprint(
            hash,
            &self.kind,
            &self.sdk_identity,
            self.sdk_image
                .as_ref()
                .ok_or_else(|| eyre::eyre!("Missing SDK image"))?
                .identity(),
            &self.files,
        );
        Ok(self)
    }

    pub(in crate::jar_build::engine) fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    #[cfg(windows)]
    pub(super) fn at_bytes(&self) -> Option<&[u8]> {
        if self.kind == "forge" {
            self.at.as_deref()
        } else {
            None
        }
    }

    /// Exact held mapping bytes from `prepare_remap`, never a physical reread.
    /// # Errors
    /// Returns an error unless this owner retains the admitted remapping bytes.
    pub(in crate::jar_build::engine) fn mapping_bytes(&self) -> Result<&[u8]> {
        ensure!(self.kind == "remap", "Mapping bytes require a remap owner");
        self.at
            .as_deref()
            .ok_or_else(|| eyre::eyre!("Admitted remap owner lost its mapping bytes"))
    }

    pub(in crate::jar_build::engine) fn recheck(
        &self,
        context: &ExecutionContext<'_>,
    ) -> Result<()> {
        #[cfg(target_os = "linux")]
        self.recheck_selection(context)?;
        recheck_captured_inputs(
            context,
            &self.sdk_identity,
            self.sdk_image.as_deref(),
            &self.files,
        )
    }

    // The caller brackets the whole consumer closure with one source-owner and
    // full SDK image check. Each owner's actual input handles/bytes and selected
    // trust remain checked; this never memoizes a successful content check.
    #[cfg(target_os = "linux")]
    pub(in crate::jar_build::engine) fn recheck_payload(
        &self,
        context: &ExecutionContext<'_>,
    ) -> Result<()> {
        self.recheck_selection(context)?;
        for file in &self.files {
            context.bail_if_cancelled()?;
            file.recheck()?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn recheck_selection(&self, context: &ExecutionContext<'_>) -> Result<()> {
        context.bail_if_cancelled()?;
        ensure!(
            clean_environment(&context.plan.host),
            "Inherited Java environment changed during preparation"
        );
        ensure!(
            context.plan.java.execution_identity.as_deref() == Some(self.sdk_identity.as_str()),
            "Selected SDK execution identity changed"
        );
        let held_image = self
            .sdk_image
            .as_ref()
            .ok_or_else(|| eyre::eyre!("Missing held SDK image"))?;
        ensure!(
            Arc::ptr_eq(held_image, &context.held_forge_sdk_image()?),
            "Selected SDK image owner changed"
        );
        crate::jar_build::java_trust::JavaTrust::recheck_optional(self.trust.as_deref())?;
        ensure!(
            context
                .plan
                .java_trust
                .for_major(context.plan.java.major_version)?
                .as_deref()
                .map_or_else(
                    || "jdk-default".to_owned(),
                    crate::jar_build::java_trust::JavaTrust::identity
                )
                == self.trust_identity,
            "selected producer Java trust changed"
        );
        Ok(())
    }

    /// Share only Sync evidence, while the original directory-lease owner stays
    /// on the calling thread through the whole parallel remap node.
    #[cfg(windows)]
    pub(in crate::jar_build::engine) fn remap_recheck(
        &self,
    ) -> impl Fn(&ExecutionContext<'_>) -> Result<()> + Sync + '_ {
        let sdk_identity = self.sdk_identity.as_str();
        let image = self.sdk_image.as_deref();
        let files = self.files.as_slice();
        move |context| recheck_captured_inputs(context, sdk_identity, image, files)
    }

    fn capture_sdk(&mut self, context: &ExecutionContext<'_>) -> Result<bool> {
        let Some(home) = context.plan.java.home.as_deref() else {
            return Ok(false);
        };
        for (role, path) in [
            ("sdk:java", context.plan.java.executable.clone()),
            (
                "sdk:javac",
                home.join(if cfg!(windows) {
                    "bin/javac.exe"
                } else {
                    "bin/javac"
                }),
            ),
            ("sdk:release", home.join("release")),
            ("sdk:modules", home.join("lib/modules")),
        ] {
            let mut request = ForgePreparationInputRequest::new(role, path);
            request.limit = 1024 * 1024 * 1024;
            if self.capture_one(context, &request)?.is_none() {
                return Ok(false);
            }
        }
        let image = match context.held_forge_sdk_image() {
            Ok(image) => image,
            Err(error) => {
                context.bail_if_cancelled()?;
                tracing::debug!(%error, "Ordinary Forge SDK image admission declined");
                return Ok(false);
            }
        };
        self.sdk_image = Some(image);
        // Four held files plus the reused bin/lib/conf image now cover the
        // same selected SDK throughout production; bind the original plan once.
        verify_named_sdk_identity(&context.plan.java)?;
        Ok(true)
    }

    fn capture_lock(
        &mut self,
        context: &ExecutionContext<'_>,
        project: &CatalogOwnedProject,
        expected: &str,
    ) -> Result<bool> {
        let selected = project.selected_input("sfm-toolchain.lock.json")?;
        let bytes = selected.output_bytes();
        let source = ForgePreparationInputRequest::new(
            "selected-lock:authored",
            project.repo_root().join(selected.source_path()),
        )
        .retained(MAX_SMALL_BYTES);
        let output = ForgePreparationInputRequest::new(
            "selected-lock:generated",
            project.project_root().join(selected.output_path()),
        )
        .retained(MAX_SMALL_BYTES);
        for (request, retained, digest) in [
            (
                source,
                selected.source_bytes(),
                sha256(selected.source_bytes()),
            ),
            (output, bytes, expected.to_owned()),
        ] {
            let Some(current) = self.capture_one(context, &request)? else {
                return Ok(false);
            };
            validate_selected_lock(&current, retained, &digest)?;
        }
        // Keep both exact lock copies held and checked throughout production.
        // The lock's unrelated records are not transformation inputs; the
        // selected artifacts and their actual bytes are captured separately.
        Ok(true)
    }

    fn capture_version(
        &mut self,
        context: &ExecutionContext<'_>,
    ) -> Result<Option<authenticated_minecraft_inputs::AuthenticatedMinecraftInputs>> {
        let artifact = &context.plan.minecraft.version_json;
        let request = ForgePreparationInputRequest::new(
            "minecraft:version-json",
            artifact.cache_path.clone(),
        )
        .pinned(resolved_artifact_hash(artifact)?)
        .retained(MAX_SMALL_BYTES);
        let Some(raw) = self.capture_one(context, &request)? else {
            return Ok(None);
        };
        // Development's current planner observed this actual parent. Binding it
        // locally does not claim an original released direct-version pin.
        match authenticated_minecraft_inputs::authenticate_pinned_version_json(
            context.plan.minecraft_version.as_str(),
            0,
            artifact
                .url
                .as_deref()
                .ok_or_else(|| eyre::eyre!("Missing version JSON URL"))?,
            &resolved_artifact_hash(artifact)?.to_string(),
            &raw,
        ) {
            Ok(parent) => Ok(Some(parent)),
            Err(error) => {
                tracing::debug!(
                    %error,
                    reason = "unsupported_version_metadata",
                    "forge_preparation_cache_declined"
                );
                Ok(None)
            }
        }
    }

    fn capture_producer_inputs(
        &mut self,
        context: &ExecutionContext<'_>,
        kind: &str,
        parent: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
    ) -> Result<bool> {
        let client = Client::builder()
            .user_agent("sfm-propagate-changes/no-gradle-toolchain")
            .build()?;
        let mut requests = Self::download_requests(context, kind, parent, &client)?;
        let tools: &[&str] = if kind == "mcp" {
            &[
                "mcp-config",
                "tool-installer-tools-1-3",
                "tool-installer-tools-1-2",
                "tool-mergetool-1-1-5",
                "tool-fart",
                "tool-forgeflower",
                "tool-diffpatch",
            ]
        } else {
            &[
                "forge-userdev",
                "forge-sources",
                "forge-universal",
                "forge-binarypatcher",
                "tool-access-transformers",
                "tool-fart",
                "tool-diffpatch",
            ]
        };
        for id in tools {
            requests.push(artifact_request(
                context,
                context.artifact(ArtifactId::from(*id))?,
            )?);
        }
        if kind == "forge" {
            if let Some(parchment) = context.maybe_artifact(ArtifactId::from("parchment-data")) {
                requests.push(artifact_request(context, parchment)?);
            }
            for relative in [
                "patch/joined-patched-sources.jar",
                "mergeMappings/output.tsrg",
                "rename/output.jar",
            ] {
                requests.push(ForgePreparationInputRequest::new(
                    format!("mcp-output:{relative}"),
                    context.mcp_output_path(relative)?,
                ));
            }
        }
        requests.sort_by(|left, right| left.role.cmp(&right.role));
        ensure!(
            requests.windows(2).all(|pair| pair[0].role != pair[1].role),
            "Ambiguous Forge preparation input role"
        );
        if !self.capacity_allows(&requests) {
            return Ok(false);
        }
        for request in requests {
            if self.capture_one(context, &request)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn parent_before_directory_lease(
        context: &ExecutionContext<'_>,
    ) -> Result<Option<authenticated_minecraft_inputs::AuthenticatedMinecraftInputs>> {
        context.plan.recheck_named_inputs()?;
        let artifact = &context.plan.minecraft.version_json;
        let hash = resolved_artifact_hash(artifact)?;
        let raw = read_named_authenticated_file(&artifact.cache_path, MAX_SMALL_BYTES)?;
        verify_named_download_bytes(&raw, &hash, None)?;
        let parent = authenticated_minecraft_inputs::authenticate_pinned_version_json(
            context.plan.minecraft_version.as_str(),
            0,
            artifact
                .url
                .as_deref()
                .ok_or_else(|| eyre::eyre!("Missing version JSON URL"))?,
            &hash.to_string(),
            &raw,
        );
        match parent {
            Ok(parent) => Ok(Some(parent)),
            Err(error) => {
                tracing::debug!(%error, reason = "unsupported_version_metadata", "forge_preparation_cache_declined");
                Ok(None)
            }
        }
    }

    fn prefetch_downloads(
        context: &ExecutionContext<'_>,
        kind: &str,
        parent: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
    ) -> Result<()> {
        let client = Client::builder()
            .user_agent("sfm-propagate-changes/no-gradle-toolchain")
            .build()?;
        for (role, _, filename) in Self::download_roles(kind) {
            let selected = parent.download(*role)?;
            let path = context.plan.minecraft_version_cache_dir.join(filename);
            acquire_authenticated_child(context, &client, parent, selected, &path)?;
        }
        Ok(())
    }

    fn download_roles(
        kind: &str,
    ) -> &'static [(
        authenticated_minecraft_inputs::MinecraftCompileDownload,
        &'static str,
        &'static str,
    )] {
        use authenticated_minecraft_inputs::MinecraftCompileDownload as Role;
        if kind == "mcp" {
            &[
                (Role::ClientJar, "client", "client.jar"),
                (Role::ServerJar, "server", "server-bundle.jar"),
                (Role::ClientMappings, "client-mappings", "client.txt"),
            ]
        } else {
            &[
                (Role::ClientMappings, "client-mappings", "client.txt"),
                (Role::ServerMappings, "server-mappings", "server.txt"),
            ]
        }
    }

    fn download_requests(
        context: &ExecutionContext<'_>,
        kind: &str,
        parent: &authenticated_minecraft_inputs::AuthenticatedMinecraftInputs,
        client: &Client,
    ) -> Result<Vec<ForgePreparationInputRequest>> {
        let roles = Self::download_roles(kind);

        let mut requests = Vec::new();
        for (role, label, filename) in roles {
            let selected = parent.download(*role)?;
            let path = context.plan.minecraft_version_cache_dir.join(filename);
            acquire_authenticated_child(context, client, parent, selected, &path)?;
            requests.push(
                ForgePreparationInputRequest::new(format!("minecraft:{label}"), path)
                    .pinned(*selected.expected_hash())
                    .sized(selected.expected_bytes()),
            );
        }
        if kind == "mcp" {
            let actual = resolve_current_minecraft_libraries(context, client)?;
            let mut expected = Vec::new();
            for selected in parent.libraries() {
                if !selected.library_allowed_for_target(env::consts::OS, env::consts::ARCH)? {
                    continue;
                }
                let relative = selected
                    .library_relative_path()
                    .ok_or_else(|| eyre::eyre!("Missing selected library path"))?;
                let path = context.plan.minecraft_libraries_dir.join(relative);
                expected.push(path.clone());
                requests.push(
                    ForgePreparationInputRequest::new(format!("library:{relative}"), path)
                        .pinned(*selected.expected_hash())
                        .sized(selected.expected_bytes()),
                );
            }
            ensure!(
                actual == expected,
                "Actual Minecraft library selection differs from captured parent"
            );
        }
        Ok(requests)
    }

    fn capture_at(
        &mut self,
        context: &ExecutionContext<'_>,
        project: &CatalogOwnedProject,
        hash: &mut Sha256,
    ) -> Result<bool> {
        let input = project.selected_input(AT_OUTPUT)?;
        let request = ForgePreparationInputRequest::new(
            "selected-project-at",
            project.project_root().join(AT_OUTPUT),
        )
        .retained(1024 * 1024);
        let Some(raw) = self.capture_one(context, &request)? else {
            return Ok(false);
        };
        ensure!(
            raw == input.output_bytes(),
            "Actual selected generated AT changed"
        );
        // The selected AT bytes are held and hashed by role. Its location in
        // a projection does not change the Forge transformation.
        append(hash, &[u8::from(input.declared_template())]);
        self.at = Some(raw);
        Ok(true)
    }

    fn capacity_allows(&self, requests: &[ForgePreparationInputRequest]) -> bool {
        if self.files.len().saturating_add(requests.len()) > MAX_INPUT_FILES {
            return false;
        }
        let directories = self
            .files
            .iter()
            .map(|input| input.path.as_path())
            .chain(requests.iter().map(|input| input.path.as_path()))
            .filter_map(Path::parent)
            .flat_map(Path::ancestors)
            .collect::<BTreeSet<_>>();
        directories.len() <= MAX_DIRECTORY_LEASES
    }

    fn capture_one(
        &mut self,
        context: &ExecutionContext<'_>,
        request: &ForgePreparationInputRequest,
    ) -> Result<Option<Vec<u8>>> {
        context.assert_allowed_input(&request.path)?;
        if !self.capacity_allows(from_ref(request)) {
            return Ok(None);
        }
        let Some(captured) = HeldForgePreparationInput::capture(
            request,
            &mut self.directories,
            &context.cancellation_token,
        )?
        else {
            return Ok(None);
        };
        let current = self.files.iter().map(|input| input.bytes).sum::<u64>();
        if current
            .checked_add(captured.input.bytes)
            .is_none_or(|bytes| bytes > MAX_INPUT_BYTES)
        {
            return Ok(None);
        }
        self.files.push(captured.input);
        // An empty vector is success for non-retained payloads; only small
        // authority inputs keep their actual bytes in this invocation owner.
        Ok(Some(captured.retained.unwrap_or_default()))
    }
}

fn reviewed_remap_identity(coordinate: Option<&str>, hash: &ContentHash, main: &str) -> bool {
    coordinate == Some(SPECIALSOURCE_REVIEWED_COORDINATE)
        && hash.to_string() == SPECIALSOURCE_REVIEWED_HASH
        && main == SPECIALSOURCE_REVIEWED_MAIN
}

fn recheck_captured_inputs(
    context: &ExecutionContext<'_>,
    sdk_identity: &str,
    image: Option<&LocalDependencyImage>,
    files: &[HeldForgePreparationInput],
) -> Result<()> {
    context.bail_if_cancelled()?;
    ensure!(
        clean_environment(&context.plan.host),
        "Inherited Java environment changed during preparation"
    );
    ensure!(
        context.plan.java.execution_identity.as_deref() == Some(sdk_identity),
        "Selected SDK execution identity changed"
    );
    context.plan.recheck_named_inputs()?;
    for file in files {
        context.bail_if_cancelled()?;
        file.recheck()?;
    }
    image
        .ok_or_else(|| eyre::eyre!("Missing held SDK image"))?
        .recheck(&context.cancellation_token)?;
    Ok(())
}

fn finish_fingerprint(
    mut hash: Sha256,
    kind: &str,
    sdk_identity: &str,
    sdk_image_identity: &str,
    files: &[HeldForgePreparationInput],
) -> String {
    append(&mut hash, kind.as_bytes());
    #[cfg(windows)]
    append(&mut hash, sdk_identity.as_bytes());
    #[cfg(target_os = "linux")]
    let _ = sdk_identity; // The separately rechecked invocation identity contains SDK paths.
    append(&mut hash, sdk_image_identity.as_bytes());
    let mut files = files.iter().collect::<Vec<_>>();
    files.sort_by(|left, right| left.role.cmp(&right.role));
    for input in files {
        if cfg!(windows) && input.role.starts_with("selected-lock:") {
            // Full-lock admission remains mandatory, but an unrelated record
            // must not split a reusable Forge/MCP transformation key.
            continue;
        }
        append(&mut hash, input.role.as_bytes());
        append(&mut hash, &input.bytes.to_le_bytes());
        append(&mut hash, input.sha256.as_bytes());
    }
    format!("sha256:{:x}", hash.finalize())
}

fn validate_selected_lock(current: &[u8], selected: &[u8], expected: &str) -> Result<()> {
    ensure!(
        current == selected && sha256(current) == expected,
        "Current selected source lock differs from its checked original bytes"
    );
    Ok(())
}

fn clean_environment(host: &crate::jar_build::HostEnvironment) -> bool {
    if cfg!(target_os = "linux")
        && !jar_build::local_dependency_cache::environment_allows_reuse(host)
    {
        return false;
    }
    environment_is_clean(|name| {
        let value = host.value(name);
        if value.is_some() {
            tracing::info!(
                environment_name = name,
                reason = "inherited_jvm_control",
                "forge_preparation_cache_declined"
            );
        }
        value
    })
}

fn environment_is_clean(mut value: impl FnMut(&str) -> Option<OsString>) -> bool {
    [
        "JAVA_TOOL_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "_JAVA_OPTIONS",
        "JDK_ALTERNATE_VM",
    ]
    .iter()
    .all(|name| value(name).is_none())
}

fn artifact_request(
    context: &ExecutionContext<'_>,
    artifact: &ArtifactPlan,
) -> Result<ForgePreparationInputRequest> {
    let mut request = ForgePreparationInputRequest::new(
        format!("artifact:{}", artifact.id),
        artifact.cache_path.clone(),
    )
    .pinned(resolved_artifact_hash(artifact)?);
    if let Some(coordinate) = &artifact.coordinate {
        let pin = context
            .plan
            .lockfile
            .as_ref()
            .and_then(|lock| {
                lock.artifacts
                    .iter()
                    .find(|pin| pin.coordinate.as_ref() == Some(coordinate))
            })
            .ok_or_else(|| eyre::eyre!("Preparation tool is absent from current lock"))?;
        if pin.weak.is_none() {
            request.expected.push(pin.hash);
        }
    }
    Ok(request)
}

#[expect(
    clippy::too_many_lines,
    reason = "Keep the ordered exact producer source regions and recipe configuration together for key review."
)]
fn recipe_basis(
    hash: &mut Sha256,
    kind: &str,
    minecraft_version: &str,
    loader_coordinate: &str,
    java_release: u32,
    mapping_channel: Option<&str>,
    mapping_version: Option<&str>,
) -> Result<()> {
    append(hash, b"sfm:ordinary_forge_preparation_actual_inputs@5");
    #[cfg(target_os = "linux")]
    {
        append(hash, b"sfm:linux_forge_preparation@1");
        append(hash, include_bytes!("linux_forge_cache.rs"));
        append(hash, include_bytes!("linux_forge_store.rs"));
        append(hash, include_bytes!("linux_forge_input.rs"));
        append(hash, include_bytes!("local_dependency_linux_image.rs"));
        append(hash, include_bytes!("local_dependency_linux_io.rs"));
        append(hash, include_bytes!("java_trust.rs"));
    };
    append(hash, kind.as_bytes());
    append(hash, env::consts::OS.as_bytes());
    append(hash, env::consts::ARCH.as_bytes());
    append(hash, minecraft_version.as_bytes());
    append(hash, loader_coordinate.as_bytes());
    append(hash, &java_release.to_le_bytes());
    for (name, value) in [
        ("mapping_channel", mapping_channel),
        ("mapping_version", mapping_version),
    ] {
        append(hash, name.as_bytes());
        append(hash, &[u8::from(value.is_some())]);
        append(hash, value.unwrap_or_default().as_bytes());
    }
    if kind == "remap" {
        append_remap_recipe(hash)?;
    }
    for (name, source) in [
        (
            "producer",
            include_bytes!("forge_preparation_producers.rs").as_slice(),
        ),
        (
            "input-algorithm",
            include_bytes!("forge_preparation_inputs.rs").as_slice(),
        ),
        (
            "held-input",
            include_bytes!("held_forge_preparation_input.rs").as_slice(),
        ),
        (
            "input-hashes",
            include_bytes!("forge_preparation_input_hashes.rs").as_slice(),
        ),
        (
            "input-request",
            include_bytes!("forge_preparation_input_request.rs").as_slice(),
        ),
        (
            "capture-model",
            include_bytes!("forge_preparation_capture.rs").as_slice(),
        ),
        (
            "mapping-helpers",
            include_bytes!("engine_mappings_compare_artifacts.rs").as_slice(),
        ),
        (
            "identifier-remapper",
            include_bytes!("source_identifier_remapper.rs").as_slice(),
        ),
        (
            "library-platform",
            include_bytes!("library_platform.rs").as_slice(),
        ),
        (
            "sdk-image",
            include_bytes!("local_dependency_image.rs").as_slice(),
        ),
        ("content-hash", include_bytes!("hash.rs").as_slice()),
        ("cargo-lock", include_bytes!("../../Cargo.lock").as_slice()),
    ] {
        append(hash, name.as_bytes());
        append(hash, source);
    }
    // Cache restore code does not produce these bytes. Its completed payload
    // is validated separately on every hit. Hash the Java and process
    // launch code that can affect a producer instead of whole engine files,
    // which also contain unrelated client/runtime and cache-consumer logic.
    for (name, source, start, end) in [
        (
            "java-argfile-and-cwd",
            include_str!("engine_execute.rs"),
            "fn java_tool_argfile_argument(",
            "impl<'a> ExecutionContext<'a> {",
        ),
        (
            "java-tool-launch",
            include_str!("engine_execute.rs"),
            "    fn run_java_tool(",
            "#[path = \"forge_preparation_cache.rs\"]",
        ),
        (
            "process-spawn-and-capture",
            include_str!("engine_run.rs"),
            "struct ProcessSpawnReport {",
            "fn trace_subprocess_bytes(",
        ),
        (
            "fresh-cache-producer-orchestration",
            include_str!("forge_preparation_cache.rs"),
            "// Never turn an old existence-only project hit into a new validated entry.",
            "fn restore_held_dev_jar(",
        ),
        (
            "ordered-classpath-dedup",
            include_str!("engine_sources.rs"),
            "fn dedup_paths_preserve_order(",
            "fn safe_path_segment(",
        ),
        (
            "java-and-mcp-archive-helpers",
            include_str!("engine_sources.rs"),
            "fn join_classpath(",
            "fn write_run_forge_dev_jar(",
        ),
        (
            "forge-inner-class-patch",
            include_str!("engine_sources.rs"),
            "fn patch_inner_class_access_in_jar(",
            "fn projected_compile_grammar_paths(",
        ),
    ] {
        append_source_region(hash, name, source, start, end)?;
    }
    append(hash, b"forge-at-transport");
    append(hash, include_bytes!("held_forge_at_transport.rs"));
    Ok(())
}

fn append_source_region(
    hash: &mut Sha256,
    name: &str,
    source: &str,
    start: &str,
    end: &str,
) -> Result<()> {
    let (_, after_start) = source.split_once(start).ok_or_else(|| {
        eyre::eyre!("Forge producer recipe `{name}` source start marker is missing: {start}")
    })?;
    let (body, _) = after_start.split_once(end).ok_or_else(|| {
        eyre::eyre!(
            "Forge producer recipe `{name}` source end marker is missing after start: {end}"
        )
    })?;
    append(hash, name.as_bytes());
    append(hash, start.as_bytes());
    append(hash, body.as_bytes());
    Ok(())
}

fn append_remap_recipe(hash: &mut Sha256) -> Result<()> {
    for (name, source) in [
        (
            "remap-launch",
            include_bytes!("engine_specialsource_launch.rs").as_slice(),
        ),
        (
            "remap-workspace",
            include_bytes!("dependency_remap_attempt.rs").as_slice(),
        ),
        (
            "remap-artifact-input",
            include_bytes!("dependency_remap_artifact_inputs.rs").as_slice(),
        ),
    ] {
        append(hash, name.as_bytes());
        append(hash, source);
    }
    // Cache lookup, restoration, publication and diagnostics do not produce
    // the remapped bytes. Bind the fresh producer and the actual SRG parser
    // and class rewrite code, which the previous whole-cache hash omitted.
    for (name, source, start, end) in [
        (
            "remap-fresh-producer",
            include_str!("dependency_remap_cache.rs"),
            "fn produce(",
            "fn observe(",
        ),
        (
            "remap-member-parser-and-rewrite",
            include_str!("engine_execute.rs"),
            "fn read_unique_srg_member_mappings(",
            "fn remove_stale_dependency_outputs(",
        ),
    ] {
        append_source_region(hash, name, source, start, end)?;
    }
    Ok(())
}

fn append(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

fn selected_project<'a>(
    context: &'a ExecutionContext<'_>,
) -> Option<(&'a CatalogOwnedProject, &'a str)> {
    match &context.plan.identity {
        BuildProjectIdentity::Development { project, target } => {
            Some((project, &target.receipt.lockfile_sha256))
        }
        #[cfg(target_os = "linux")]
        BuildProjectIdentity::Catalog { frozen } => Some((
            frozen.project(),
            &frozen.dependencies().receipt().source_lock_sha256,
        )),
        _ => None,
    }
}
fn supported(context: &ExecutionContext<'_>) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(project) = context.plan.named_project() {
        return super::super::named_forge_compile_recipe_for_project(project).is_ok();
    }
    context.plan.minecraft_version.as_str() == "1.19.2"
        && context.plan.loader_toolchain.kind == LoaderToolchainKind::ForgeGradleForge
        && context
            .plan
            .identity
            .development_target()
            .is_some_and(|t| t.receipt.loader == "forge")
}
