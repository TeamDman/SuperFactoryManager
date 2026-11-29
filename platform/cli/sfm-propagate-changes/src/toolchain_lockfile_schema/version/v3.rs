use crate::jar_build::SourceBuildProvenance;
use crate::jar_build::SourceGitProvenance;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::json_path::JsonPath;
use crate::paths;
use crate::toolchain_lockfile_schema::neoform::NeoformToolchain;
use facet::Facet;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::mem::take;
use std::path::Path;
use std::path::PathBuf;

pub(crate) const SCHEMA_VERSION: u32 = 3;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ArtifactLockfileV3 {
    pub(crate) schema_version: u32,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) neoform: Option<NeoformToolchain>,
    pub(crate) platform: PlatformV3,
    pub(crate) policy: LockfilePolicyV3,
    pub(crate) repositories: Vec<RepositoryV3>,
    pub(crate) dependencies: Vec<DependencyV3>,
    pub(crate) artifacts: Vec<ArtifactV3>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct PlatformV3 {
    pub(crate) minecraft_dependency: String,
    pub(crate) loader_dependency: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct LockfilePolicyV3 {
    pub(crate) allow_local_artifact_cache: bool,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct RepositoryV3 {
    pub(crate) id: String,
    pub(crate) url: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct DependencyV3 {
    pub(crate) id: String,
    pub(crate) kind: DependencyKindV3,
    pub(crate) role: DependencyRoleV3,
    #[facet(default)]
    pub(crate) display_name: Option<String>,
    #[facet(default)]
    pub(crate) project_url: Option<String>,
    #[facet(default)]
    pub(crate) notes: Option<String>,
    pub(crate) components: Vec<DependencyComponentV3>,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum DependencyKindV3 {
    Minecraft,
    Loader,
    Mod,
    Library,
    Tool,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum DependencyRoleV3 {
    Platform,
    Integration,
    Build,
    Test,
    Library,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct DependencyComponentV3 {
    pub(crate) id: String,
    pub(crate) declaration: ComponentDeclarationV3,
    pub(crate) derived_checks: ComponentDerivedChecksV3,
    pub(crate) source_providers: Vec<SourceProviderV3>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ComponentDeclarationV3 {
    pub(crate) acquisition: ComponentAcquisitionV3,
    pub(crate) scopes: Vec<DependencyScopeV3>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) bundle: Option<BundlePolicyV3>,
    pub(crate) artifact_treatment: ArtifactTreatmentV3,
    pub(crate) data_run_policy: DataRunPolicyV3,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct BundlePolicyV3 {
    pub(crate) accepted_version_range: String,
    pub(crate) artifact_version: String,
    pub(crate) is_obfuscated: bool,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum ComponentAcquisitionV3 {
    Maven(MavenAcquisitionV3),
    CurseForge(CurseForgeAcquisitionV3),
    Http(HttpAcquisitionV3),
    Toolchain(ToolchainAcquisitionV3),
    SourceBuild(SourceBuildAcquisitionV3),
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct MavenAcquisitionV3 {
    pub(crate) requested_coordinate: String,
    pub(crate) repository_id: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct CurseForgeAcquisitionV3 {
    pub(crate) project_id: u64,
    pub(crate) file_id: u64,
    pub(crate) slug: String,
    pub(crate) repository_id: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct HttpAcquisitionV3 {
    pub(crate) url: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ToolchainAcquisitionV3 {
    pub(crate) kind: ToolchainComponentKindV3,
    pub(crate) requested_version: String,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct SourceBuildAcquisitionV3 {
    pub(crate) artifact_id: String,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum ToolchainComponentKindV3 {
    Minecraft,
    Loader,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum DependencyScopeV3 {
    AnnotationProcessor,
    Codegen,
    Compile,
    Runtime,
    GametestCompile,
    GametestRuntime,
    TestCompile,
    TestAnnotationProcessor,
    TestRuntime,
    Bundle,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum ArtifactTreatmentV3 {
    LoaderManagedMod,
    Plain,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum DataRunPolicyV3 {
    Exclude,
    Include,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ComponentDerivedChecksV3 {
    pub(crate) artifact_id: String,
    #[facet(default)]
    pub(crate) resolved_coordinate: Option<String>,
    pub(crate) expected_hash: ContentHash,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_path: PathBuf,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum SourceProviderV3 {
    MavenSources(MavenSourceProviderV3),
    Git(GitSourceProviderV3),
    Decompile(DecompileSourceProviderV3),
    PlatformPipeline(PlatformPipelineSourceProviderV3),
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct MavenSourceProviderV3 {
    pub(crate) id: String,
    pub(crate) declaration: MavenSourceDeclarationV3,
    pub(crate) derived_checks: MavenSourceDerivedChecksV3,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct MavenSourceDeclarationV3 {
    pub(crate) requested_coordinate: String,
    pub(crate) repository_id: String,
    pub(crate) roots: Vec<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct MavenSourceDerivedChecksV3 {
    pub(crate) resolved_coordinate: String,
    pub(crate) url: String,
    pub(crate) hash: ContentHash,
    #[facet(proxy = JsonPath)]
    pub(crate) archive_cache_path: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) tree_cache_path: PathBuf,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct GitSourceProviderV3 {
    pub(crate) id: String,
    pub(crate) declaration: GitSourceDeclarationV3,
    pub(crate) derived_checks: GitSourceDerivedChecksV3,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct GitSourceDeclarationV3 {
    pub(crate) remote_url: String,
    pub(crate) requested_revision: String,
    pub(crate) roots: Vec<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct GitSourceDerivedChecksV3 {
    pub(crate) commit: String,
    #[facet(proxy = JsonPath)]
    pub(crate) repository_cache_path: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) tree_cache_path: PathBuf,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct DecompileSourceProviderV3 {
    pub(crate) id: String,
    pub(crate) declaration: DecompileSourceDeclarationV3,
    pub(crate) derived_checks: DecompileSourceDerivedChecksV3,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct DecompileSourceDeclarationV3 {
    pub(crate) roots: Vec<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct DecompileSourceDerivedChecksV3 {
    pub(crate) binary_artifact_id: String,
    pub(crate) decompiler_artifact_id: String,
    pub(crate) fingerprint: String,
    #[facet(proxy = JsonPath)]
    pub(crate) tree_cache_path: PathBuf,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct PlatformPipelineSourceProviderV3 {
    pub(crate) id: String,
    pub(crate) declaration: PlatformPipelineSourceDeclarationV3,
    pub(crate) derived_checks: PlatformPipelineSourceDerivedChecksV3,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct PlatformPipelineSourceDeclarationV3 {
    pub(crate) kind: ToolchainComponentKindV3,
    pub(crate) roots: Vec<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct PlatformPipelineSourceDerivedChecksV3 {
    pub(crate) fingerprint: String,
    #[facet(proxy = JsonPath)]
    pub(crate) tree_cache_path: PathBuf,
    /// Current catalog-only source route. Historical branch providers omit it.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) catalog_projection: Option<String>,
    /// SHA-256 of the exact catalog-produced source JAR beside the filetree.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) source_jar_sha256: Option<String>,
    /// Alternative catalog pin for a producer whose ZIP container timestamps
    /// vary while the complete named, decompressed source payload is stable.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) source_payload_sha256: Option<String>,
    /// Older locks can carry the digest of the sidecar that supplied this provider.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) source_binding_sha256: Option<String>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ArtifactV3 {
    pub(crate) id: String,
    #[facet(default)]
    pub(crate) owner: Option<ArtifactOwnerV3>,
    pub(crate) purposes: Vec<ArtifactPurposeV3>,
    #[facet(default)]
    pub(crate) coordinate: Option<String>,
    #[facet(default)]
    pub(crate) repository_id: Option<String>,
    #[facet(default)]
    pub(crate) url: Option<String>,
    pub(crate) hash: ContentHash,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_path: PathBuf,
    pub(crate) provenance: ArtifactProvenanceV3,
    #[facet(default)]
    pub(crate) source_git: Option<SourceGitProvenance>,
    #[facet(default)]
    pub(crate) source_build: Option<SourceBuildProvenance>,
    #[facet(default)]
    pub(crate) weak: Option<WeakArtifactValidationV3>,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ArtifactOwnerV3 {
    pub(crate) dependency_id: String,
    pub(crate) component_id: String,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum ArtifactPurposeV3 {
    Build,
    Runtime,
    Gametest,
    Test,
    Toolchain,
    SourceTool,
}

#[derive(Clone, Copy, Debug, Eq, Facet, Hash, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum ArtifactProvenanceV3 {
    RemoteMaven,
    RemoteHttp,
    ToolchainGenerated,
    SourceBuild,
}

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct WeakArtifactValidationV3 {
    #[facet(proxy = JsonPath)]
    pub(crate) metadata_path: PathBuf,
    pub(crate) mod_id: String,
    pub(crate) version: String,
}

impl ArtifactLockfileV3 {
    pub(crate) fn minecraft_version(&self) -> eyre::Result<&str> {
        let mut versions = self
            .dependencies
            .iter()
            .filter(|dependency| dependency.id == self.platform.minecraft_dependency)
            .flat_map(|dependency| &dependency.components)
            .filter_map(|component| match &component.declaration.acquisition {
                ComponentAcquisitionV3::Toolchain(toolchain)
                    if toolchain.kind == ToolchainComponentKindV3::Minecraft =>
                {
                    Some(toolchain.requested_version.as_str())
                }
                _ => None,
            });
        let version = versions.next().ok_or_else(|| {
            eyre::eyre!("Minecraft platform dependency has no Minecraft toolchain component")
        })?;
        eyre::ensure!(
            versions.all(|other| other == version),
            "Minecraft platform dependency requests conflicting Minecraft versions"
        );
        Ok(version)
    }

    pub(crate) fn validate(&self) -> eyre::Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            eyre::bail!(
                "v3 lockfile declares schema_version {}, expected {SCHEMA_VERSION}",
                self.schema_version
            );
        }

        let repository_ids = collect_unique_ids(
            self.repositories
                .iter()
                .map(|repository| repository.id.as_str()),
            "repository",
        )?;
        for repository in &self.repositories {
            require_nonempty(&repository.url, "repository URL")?;
        }

        let artifact_ids = collect_unique_ids(
            self.artifacts.iter().map(|artifact| artifact.id.as_str()),
            "artifact",
        )?;
        for artifact in &self.artifacts {
            if artifact.purposes.is_empty() {
                eyre::bail!(
                    "artifact `{}` must declare at least one purpose",
                    artifact.id
                );
            }
            validate_portable_path(&artifact.cache_path, "artifact cache path")?;
            if let Some(repository_id) = &artifact.repository_id {
                require_reference(&repository_ids, repository_id, "repository")?;
            }
            if let Some(weak) = &artifact.weak {
                validate_portable_path(&weak.metadata_path, "weak metadata path")?;
                require_nonempty(&weak.mod_id, "weak validation mod id")?;
                require_nonempty(&weak.version, "weak validation version")?;
            }
            validate_artifact_provenance(artifact)?;
        }

        let dependency_ids = collect_unique_ids(
            self.dependencies
                .iter()
                .map(|dependency| dependency.id.as_str()),
            "dependency",
        )?;
        require_reference(
            &dependency_ids,
            &self.platform.minecraft_dependency,
            "Minecraft dependency",
        )?;
        require_reference(
            &dependency_ids,
            &self.platform.loader_dependency,
            "loader dependency",
        )?;

        for dependency in &self.dependencies {
            if dependency.components.is_empty() {
                eyre::bail!(
                    "dependency `{}` must declare at least one component",
                    dependency.id
                );
            }
            let component_ids = collect_unique_ids(
                dependency
                    .components
                    .iter()
                    .map(|component| component.id.as_str()),
                "component",
            )?;
            for component in &dependency.components {
                validate_component(component, &repository_ids, &artifact_ids, &self.artifacts)?;
            }
            for owner in self
                .artifacts
                .iter()
                .filter_map(|artifact| artifact.owner.as_ref())
                .filter(|owner| owner.dependency_id == dependency.id)
            {
                require_reference(&component_ids, &owner.component_id, "component")?;
            }
        }

        validate_unique_nested_bundle_paths(&self.dependencies)?;

        validate_platform_dependency(
            self,
            &self.platform.minecraft_dependency,
            DependencyKindV3::Minecraft,
        )?;
        validate_platform_dependency(
            self,
            &self.platform.loader_dependency,
            DependencyKindV3::Loader,
        )?;
        Ok(())
    }
}

fn validate_unique_nested_bundle_paths(dependencies: &[DependencyV3]) -> eyre::Result<()> {
    let mut nested_paths = BTreeSet::new();
    for dependency in dependencies {
        for component in &dependency.components {
            if component.declaration.bundle.is_none() {
                continue;
            }
            let coordinate = component
                .derived_checks
                .resolved_coordinate
                .as_deref()
                .ok_or_else(|| {
                    eyre::eyre!(
                        "bundle component {}/{} has no resolved coordinate",
                        dependency.id,
                        component.id
                    )
                })?;
            let path = nested_jar_path(coordinate)?;
            if !nested_paths.insert(path.clone()) {
                eyre::bail!(
                    "bundle component `{}/{}` produces duplicate nested path `{path}`",
                    dependency.id,
                    component.id
                );
            }
        }
    }
    Ok(())
}

fn validate_artifact_provenance(artifact: &ArtifactV3) -> eyre::Result<()> {
    match artifact.provenance {
        ArtifactProvenanceV3::SourceBuild => {
            let source_git = artifact.source_git.as_ref().ok_or_else(|| {
                eyre::eyre!(
                    "source-build artifact `{}` is missing its locked Git provenance",
                    artifact.id
                )
            })?;
            let source_build = artifact.source_build.as_ref().ok_or_else(|| {
                eyre::eyre!(
                    "source-build artifact `{}` is missing its locked build recipe",
                    artifact.id
                )
            })?;
            validate_portable_path(&source_git.root, "source-build Git root")?;
            require_nonempty(&source_git.commit, "source-build Git commit")?;
            require_nonempty(&source_git.branch, "source-build Git branch")?;
            require_nonempty(
                source_git.remote_url.as_deref().unwrap_or_default(),
                "source-build Git remote URL",
            )?;
            if source_git.dirty {
                eyre::bail!(
                    "source-build artifact `{}` must not depend on a dirty Git checkout",
                    artifact.id
                );
            }
            if source_build.tasks.is_empty()
                || source_build.tasks.iter().any(|task| task.trim().is_empty())
            {
                eyre::bail!(
                    "source-build artifact `{}` must declare non-empty build tasks",
                    artifact.id
                );
            }
            validate_portable_path(&source_build.output_path, "source-build output path")
        }
        _ if artifact.source_git.is_some() || artifact.source_build.is_some() => {
            eyre::bail!(
                "non-source-build artifact `{}` must not carry source-build provenance",
                artifact.id
            );
        }
        _ => Ok(()),
    }
}

fn validate_component(
    component: &DependencyComponentV3,
    repository_ids: &BTreeSet<&str>,
    artifact_ids: &BTreeSet<&str>,
    artifacts: &[ArtifactV3],
) -> eyre::Result<()> {
    if component.declaration.scopes.is_empty() {
        eyre::bail!(
            "component `{}` must declare at least one scope",
            component.id
        );
    }
    let unique_scopes = component
        .declaration
        .scopes
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    if unique_scopes.len() != component.declaration.scopes.len() {
        eyre::bail!("component `{}` contains duplicate scopes", component.id);
    }
    let has_bundle_scope = unique_scopes.contains(&DependencyScopeV3::Bundle);
    match (&component.declaration.bundle, has_bundle_scope) {
        (None, true) => {
            eyre::bail!(
                "component `{}` has bundle scope but no bundle policy",
                component.id
            );
        }
        (Some(_), false) => {
            eyre::bail!(
                "component `{}` has bundle policy without bundle scope",
                component.id
            );
        }
        _ => {}
    }

    validate_component_acquisition(
        &component.declaration.acquisition,
        repository_ids,
        artifact_ids,
        artifacts,
    )?;

    require_reference(
        artifact_ids,
        &component.derived_checks.artifact_id,
        "artifact",
    )?;
    validate_portable_path(&component.derived_checks.cache_path, "component cache path")?;
    let artifact = artifacts
        .iter()
        .find(|artifact| artifact.id == component.derived_checks.artifact_id)
        .ok_or_else(|| {
            eyre::eyre!(
                "component {} references missing artifact {}",
                component.id,
                component.derived_checks.artifact_id
            )
        })?;
    if artifact.hash != component.derived_checks.expected_hash
        || !portable_paths_equal(&artifact.cache_path, &component.derived_checks.cache_path)
    {
        eyre::bail!(
            "component `{}` derived checks disagree with artifact `{}`",
            component.id,
            artifact.id
        );
    }
    validate_component_bundle(component)?;

    let provider_ids = collect_unique_ids(
        component.source_providers.iter().map(SourceProviderV3::id),
        "source provider",
    )?;
    if provider_ids.len() != component.source_providers.len() {
        eyre::bail!(
            "component `{}` contains duplicate source providers",
            component.id
        );
    }
    for provider in &component.source_providers {
        provider.validate(repository_ids, artifact_ids)?;
    }
    Ok(())
}

fn validate_component_acquisition(
    acquisition: &ComponentAcquisitionV3,
    repository_ids: &BTreeSet<&str>,
    artifact_ids: &BTreeSet<&str>,
    artifacts: &[ArtifactV3],
) -> eyre::Result<()> {
    match acquisition {
        ComponentAcquisitionV3::Maven(acquisition) => {
            require_nonempty(&acquisition.requested_coordinate, "Maven coordinate")?;
            require_reference(repository_ids, &acquisition.repository_id, "repository")?;
        }
        ComponentAcquisitionV3::CurseForge(acquisition) => {
            require_nonempty(&acquisition.slug, "CurseForge slug")?;
            require_reference(repository_ids, &acquisition.repository_id, "repository")?;
        }
        ComponentAcquisitionV3::Http(acquisition) => {
            require_nonempty(&acquisition.url, "HTTP URL")?;
        }
        ComponentAcquisitionV3::Toolchain(acquisition) => {
            require_nonempty(&acquisition.requested_version, "toolchain version")?;
        }
        ComponentAcquisitionV3::SourceBuild(acquisition) => {
            require_reference(artifact_ids, &acquisition.artifact_id, "artifact")?;
            let artifact = artifacts
                .iter()
                .find(|artifact| artifact.id == acquisition.artifact_id)
                .ok_or_else(|| {
                    eyre::eyre!(
                        "source-build acquisition references missing artifact {}",
                        acquisition.artifact_id
                    )
                })?;
            if artifact.provenance != ArtifactProvenanceV3::SourceBuild {
                eyre::bail!(
                    "source-build acquisition `{}` must reference a source-build artifact",
                    acquisition.artifact_id
                );
            }
            if artifact.coordinate.is_none() {
                eyre::bail!(
                    "source-build acquisition `{}` requires an artifact coordinate",
                    acquisition.artifact_id
                );
            }
        }
    }
    Ok(())
}

fn validate_component_bundle(component: &DependencyComponentV3) -> eyre::Result<()> {
    let Some(bundle) = &component.declaration.bundle else {
        return Ok(());
    };
    if bundle.is_obfuscated {
        eyre::bail!(
            "component `{}` bundle policy must use is_obfuscated=false for plain Java libraries",
            component.id
        );
    }
    let coordinate = component
        .derived_checks
        .resolved_coordinate
        .as_deref()
        .ok_or_else(|| {
            eyre::eyre!(
                "component `{}` bundle policy requires a resolved Maven coordinate",
                component.id
            )
        })?;
    let selected_version = coordinate_version(coordinate)?;
    if selected_version != bundle.artifact_version {
        eyre::bail!(
            "component `{}` bundle artifact_version `{}` does not match resolved coordinate version `{selected_version}`",
            component.id,
            bundle.artifact_version
        );
    }
    validate_restricted_maven_range(&bundle.accepted_version_range, &bundle.artifact_version)
        .map_err(|error| {
            eyre::eyre!(
                "component `{}` has invalid bundle accepted_version_range: {error}",
                component.id
            )
        })
}

fn coordinate_version(coordinate: &str) -> eyre::Result<&str> {
    let notation = coordinate
        .split_once('@')
        .map_or(coordinate, |(left, _)| left);
    let parts = notation.split(':').collect::<Vec<_>>();
    match parts.as_slice() {
        [_, _, version] | [_, _, version, _] if !version.is_empty() => Ok(version),
        _ => {
            eyre::bail!("invalid resolved Maven coordinate `{coordinate}`");
        }
    }
}

fn nested_jar_path(coordinate: &str) -> eyre::Result<String> {
    let (notation, extension) = coordinate
        .split_once('@')
        .map_or((coordinate, "jar"), |(left, right)| (left, right));
    let parts = notation.split(':').collect::<Vec<_>>();
    let file_name = match parts.as_slice() {
        [_, artifact, version] => format!("{artifact}-{version}.{extension}"),
        [_, artifact, version, classifier] => {
            format!("{artifact}-{version}-{classifier}.{extension}")
        }
        _ => {
            eyre::bail!("invalid resolved Maven coordinate `{coordinate}`");
        }
    };
    Ok(format!("META-INF/jarjar/{file_name}"))
}

fn validate_restricted_maven_range(range: &str, selected: &str) -> eyre::Result<()> {
    if range.len() < 3 {
        eyre::bail!("`{range}` is not a restricted Maven version range");
    }
    let lower_inclusive = range.starts_with('[');
    let lower_exclusive = range.starts_with('(');
    let upper_inclusive = range.ends_with(']');
    let upper_exclusive = range.ends_with(')');
    if !(lower_inclusive || lower_exclusive) || !(upper_inclusive || upper_exclusive) {
        eyre::bail!("`{range}` must use Maven interval delimiters");
    }
    let inner = &range[1..range.len() - 1];
    if !inner.contains(',') {
        if !lower_inclusive || !upper_inclusive || inner.is_empty() {
            eyre::bail!("a single-version Maven range must use `[version]`");
        }
        if compare_maven_versions(selected, inner) != Ordering::Equal {
            eyre::bail!("selected version `{selected}` is outside `{range}`");
        }
        return Ok(());
    }
    let mut bounds = inner.split(',');
    let lower = bounds.next().unwrap_or_default().trim();
    let upper = bounds.next().unwrap_or_default().trim();
    if bounds.next().is_some() || (lower.is_empty() && upper.is_empty()) {
        eyre::bail!("`{range}` must be one restricted Maven interval");
    }
    if !lower.is_empty() {
        let ordering = compare_maven_versions(selected, lower);
        if ordering == Ordering::Less || (ordering == Ordering::Equal && lower_exclusive) {
            eyre::bail!("selected version `{selected}` is below `{range}`");
        }
    }
    if !upper.is_empty() {
        let ordering = compare_maven_versions(selected, upper);
        if ordering == Ordering::Greater || (ordering == Ordering::Equal && upper_exclusive) {
            eyre::bail!("selected version `{selected}` is above `{range}`");
        }
    }
    Ok(())
}

fn compare_maven_versions(left: &str, right: &str) -> Ordering {
    let left = version_tokens(left);
    let right = version_tokens(right);
    let length = left.len().max(right.len());
    for index in 0..length {
        let left = left.get(index).map_or("0", String::as_str);
        let right = right.get(index).map_or("0", String::as_str);
        let ordering = match (
            left.chars().all(|character| character.is_ascii_digit()),
            right.chars().all(|character| character.is_ascii_digit()),
        ) {
            (true, true) => {
                let left = left.trim_start_matches('0');
                let right = right.trim_start_matches('0');
                left.len().cmp(&right.len()).then_with(|| left.cmp(right))
            }
            _ => left.to_ascii_lowercase().cmp(&right.to_ascii_lowercase()),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    Ordering::Equal
}

fn version_tokens(version: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut numeric = None;
    for character in version.chars() {
        if matches!(character, '.' | '-' | '_' | '+') {
            if !current.is_empty() {
                tokens.push(take(&mut current));
            }
            numeric = None;
            continue;
        }
        let next_numeric = character.is_ascii_digit();
        if numeric.is_some_and(|value| value != next_numeric) && !current.is_empty() {
            tokens.push(take(&mut current));
        }
        current.push(character);
        numeric = Some(next_numeric);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

impl SourceProviderV3 {
    fn id(&self) -> &str {
        match self {
            Self::MavenSources(provider) => &provider.id,
            Self::Git(provider) => &provider.id,
            Self::Decompile(provider) => &provider.id,
            Self::PlatformPipeline(provider) => &provider.id,
        }
    }

    fn validate(
        &self,
        repository_ids: &BTreeSet<&str>,
        artifact_ids: &BTreeSet<&str>,
    ) -> eyre::Result<()> {
        require_nonempty(self.id(), "source provider id")?;
        match self {
            Self::MavenSources(provider) => {
                require_reference(
                    repository_ids,
                    &provider.declaration.repository_id,
                    "repository",
                )?;
                require_nonempty(
                    &provider.declaration.requested_coordinate,
                    "Maven source coordinate",
                )?;
                require_nonempty(
                    &provider.derived_checks.resolved_coordinate,
                    "resolved Maven source coordinate",
                )?;
                validate_portable_path(
                    &provider.derived_checks.archive_cache_path,
                    "Maven source archive path",
                )?;
                validate_portable_path(
                    &provider.derived_checks.tree_cache_path,
                    "Maven source tree path",
                )?;
            }
            Self::Git(provider) => {
                require_nonempty(&provider.declaration.remote_url, "Git remote URL")?;
                require_nonempty(
                    &provider.declaration.requested_revision,
                    "Git requested revision",
                )?;
                require_nonempty(&provider.derived_checks.commit, "Git commit")?;
                validate_portable_path(
                    &provider.derived_checks.repository_cache_path,
                    "Git repository path",
                )?;
                validate_portable_path(&provider.derived_checks.tree_cache_path, "Git tree path")?;
            }
            Self::Decompile(provider) => {
                require_reference(
                    artifact_ids,
                    &provider.derived_checks.binary_artifact_id,
                    "binary artifact",
                )?;
                require_reference(
                    artifact_ids,
                    &provider.derived_checks.decompiler_artifact_id,
                    "decompiler artifact",
                )?;
                require_nonempty(
                    &provider.derived_checks.fingerprint,
                    "decompiler fingerprint",
                )?;
                validate_portable_path(
                    &provider.derived_checks.tree_cache_path,
                    "decompiled source tree path",
                )?;
            }
            Self::PlatformPipeline(provider) => provider.validate()?,
        }
        Ok(())
    }
}

impl PlatformPipelineSourceProviderV3 {
    fn validate(&self) -> eyre::Result<()> {
        require_nonempty(
            &self.derived_checks.fingerprint,
            "platform source fingerprint",
        )?;
        if let Some(binding) = self.derived_checks.source_binding_sha256.as_deref() {
            eyre::ensure!(
                binding.strip_prefix("sha256:").is_some_and(|hex| {
                    hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                }) && self.derived_checks.source_payload_sha256.is_some(),
                "shared source binding requires a full digest and payload pin"
            );
        }
        validate_portable_path(
            &self.derived_checks.tree_cache_path,
            "platform source tree path",
        )?;
        match (
            &self.derived_checks.catalog_projection,
            &self.derived_checks.source_jar_sha256,
            &self.derived_checks.source_payload_sha256,
        ) {
            (None, None, None) => {}
            (Some(projection), Some(hash), None) | (Some(projection), None, Some(hash)) => {
                require_nonempty(projection, "catalog platform source projection")?;
                eyre::ensure!(
                    hash.strip_prefix("sha256:").is_some_and(|hex| {
                        hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                    }),
                    "catalog platform source requires a full SHA-256 source identity"
                );
                eyre::ensure!(
                    paths::portable_cache_relative(&self.derived_checks.tree_cache_path)?.is_some(),
                    "catalog platform source tree must live in the selected shared cache"
                );
            }
            _ => {
                eyre::bail!(
                    "catalog platform source requires projection and exactly one source identity"
                );
            }
        }
        Ok(())
    }
}

fn validate_platform_dependency(
    lockfile: &ArtifactLockfileV3,
    dependency_id: &str,
    expected_kind: DependencyKindV3,
) -> eyre::Result<()> {
    let dependency = lockfile
        .dependencies
        .iter()
        .find(|dependency| dependency.id == dependency_id)
        .ok_or_else(|| eyre::eyre!("platform references missing dependency {dependency_id}"))?;
    if dependency.kind != expected_kind || dependency.role != DependencyRoleV3::Platform {
        eyre::bail!(
            "platform dependency `{dependency_id}` must have kind {expected_kind:?} and role platform"
        );
    }
    Ok(())
}

fn collect_unique_ids<'a>(
    values: impl IntoIterator<Item = &'a str>,
    kind: &str,
) -> eyre::Result<BTreeSet<&'a str>> {
    let mut ids = BTreeSet::new();
    for value in values {
        require_nonempty(value, &format!("{kind} id"))?;
        if !ids.insert(value) {
            eyre::bail!("duplicate {kind} id `{value}`");
        }
    }
    Ok(ids)
}

fn require_reference(values: &BTreeSet<&str>, value: &str, kind: &str) -> eyre::Result<()> {
    if !values.contains(value) {
        eyre::bail!("unknown {kind} reference `{value}`");
    }
    Ok(())
}

fn require_nonempty(value: &str, label: &str) -> eyre::Result<()> {
    if value.trim().is_empty() {
        eyre::bail!("{label} must not be empty");
    }
    Ok(())
}

fn validate_portable_path(path: &Path, label: &str) -> eyre::Result<()> {
    if path.is_absolute() {
        eyre::bail!("{label} must be portable, got `{}`", path.display());
    }
    paths::portable_cache_relative(path)?;
    Ok(())
}

// Lockfile paths are portable strings, not paths in the host filesystem.
// Treat either separator as the same byte without resolving components, folding
// case, or using lossy Unicode conversion that could conflate distinct paths.
fn portable_paths_equal(left: &Path, right: &Path) -> bool {
    let (Some(left), Some(right)) = (left.to_str(), right.to_str()) else {
        return false;
    };
    let separators = |byte| if byte == b'\\' { b'/' } else { byte };
    left.bytes()
        .map(separators)
        .eq(right.bytes().map(separators))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jar_build::hash::ContentHashAlgorithm;
    use crate::toolchain_lockfile_schema::api::parse_document;

    fn hash(seed: u8) -> ContentHash {
        ContentHash {
            value: [seed; 20],
            algorithm: ContentHashAlgorithm::Sha1,
        }
    }

    fn artifact(id: &str, seed: u8) -> ArtifactV3 {
        ArtifactV3 {
            id: id.to_string(),
            owner: None,
            purposes: vec![ArtifactPurposeV3::Toolchain],
            coordinate: Some(format!("test:{id}:1")),
            repository_id: Some("central".to_string()),
            url: Some(format!("https://repo.example/{id}.jar")),
            hash: hash(seed),
            cache_path: PathBuf::from(format!("$sfm-cache/maven/{id}.jar")),
            provenance: ArtifactProvenanceV3::RemoteMaven,
            source_git: None,
            source_build: None,
            weak: None,
        }
    }

    fn platform_dependency(
        id: &str,
        kind: DependencyKindV3,
        toolchain_kind: ToolchainComponentKindV3,
        artifact_id: &str,
        seed: u8,
    ) -> DependencyV3 {
        DependencyV3 {
            id: id.to_string(),
            kind,
            role: DependencyRoleV3::Platform,
            display_name: None,
            project_url: None,
            notes: None,
            components: vec![DependencyComponentV3 {
                id: "main".to_string(),
                declaration: ComponentDeclarationV3 {
                    acquisition: ComponentAcquisitionV3::Toolchain(ToolchainAcquisitionV3 {
                        kind: toolchain_kind,
                        requested_version: "1.19.2".to_string(),
                    }),
                    scopes: vec![DependencyScopeV3::Compile, DependencyScopeV3::Runtime],
                    bundle: None,
                    artifact_treatment: ArtifactTreatmentV3::Plain,
                    data_run_policy: DataRunPolicyV3::Exclude,
                },
                derived_checks: ComponentDerivedChecksV3 {
                    artifact_id: artifact_id.to_string(),
                    resolved_coordinate: Some(format!("test:{artifact_id}:1")),
                    expected_hash: hash(seed),
                    cache_path: PathBuf::from(format!("$sfm-cache/maven/{artifact_id}.jar")),
                },
                source_providers: Vec::new(),
            }],
        }
    }

    fn fixture() -> ArtifactLockfileV3 {
        ArtifactLockfileV3 {
            neoform: None,
            schema_version: SCHEMA_VERSION,
            platform: PlatformV3 {
                minecraft_dependency: "minecraft".to_string(),
                loader_dependency: "loader".to_string(),
            },
            policy: LockfilePolicyV3 {
                allow_local_artifact_cache: false,
            },
            repositories: vec![RepositoryV3 {
                id: "central".to_string(),
                url: "https://repo.example/".to_string(),
            }],
            dependencies: vec![
                platform_dependency(
                    "minecraft",
                    DependencyKindV3::Minecraft,
                    ToolchainComponentKindV3::Minecraft,
                    "minecraft-main",
                    1,
                ),
                platform_dependency(
                    "loader",
                    DependencyKindV3::Loader,
                    ToolchainComponentKindV3::Loader,
                    "loader-main",
                    2,
                ),
            ],
            artifacts: vec![artifact("minecraft-main", 1), artifact("loader-main", 2)],
        }
    }

    #[test]
    fn v3_effective_model_roundtrips_and_top_level_parser_rejects_v3() {
        let lockfile = fixture();
        lockfile.validate().expect("fixture should validate");
        let json = facet_json::to_string_pretty(&lockfile).expect("v3 should serialize");
        let parsed: ArtifactLockfileV3 =
            facet_json::from_str(&json).expect("effective v3 model should deserialize");
        assert_eq!(parsed, lockfile);
        assert!(
            parse_document(&json).is_err(),
            "top-level document parser only accepts schema version 4"
        );
    }

    #[test]
    fn v3_rejects_duplicate_dependency_ids() {
        let mut lockfile = fixture();
        lockfile.dependencies[1].id = "minecraft".to_string();
        let error = lockfile
            .validate()
            .expect_err("duplicate dependencies should fail");
        assert!(error.to_string().contains("duplicate dependency id"));
    }

    #[test]
    fn v3_rejects_component_checks_that_disagree_with_artifact() {
        let mut lockfile = fixture();
        lockfile.dependencies[0].components[0]
            .derived_checks
            .expected_hash = hash(9);
        let error = lockfile
            .validate()
            .expect_err("mismatched component checks should fail");
        assert!(error.to_string().contains("derived checks disagree"));
    }

    #[test]
    fn component_cache_path_identity_is_independent_of_host_separators() {
        let mut lockfile = fixture();
        lockfile.dependencies[0].components[0]
            .derived_checks
            .cache_path = PathBuf::from(r"$sfm-cache\maven/minecraft-main.jar");
        lockfile.validate().expect("mixed separators should agree");

        lockfile.dependencies[0].components[0]
            .derived_checks
            .expected_hash = hash(9);
        assert!(
            lockfile
                .validate()
                .unwrap_err()
                .to_string()
                .contains("derived checks disagree")
        );
    }

    #[test]
    fn portable_path_identity_does_not_collapse_other_differences() {
        let path = Path::new("$sfm-cache/maven/group/file.jar");
        assert!(portable_paths_equal(
            path,
            Path::new(r"$sfm-cache\maven/group\file.jar")
        ));
        for different in [
            "$sfm-cache/maven/group/other.jar",
            "$sfm-cache/maven/Group/file.jar",
            "$sfm-cache/maven//group/file.jar",
            "$sfm-cache/maven/other/../group/file.jar",
        ] {
            assert!(
                !portable_paths_equal(path, Path::new(different)),
                "{different}"
            );
        }
        let mut lockfile = fixture();
        lockfile.dependencies[0].components[0]
            .derived_checks
            .cache_path = PathBuf::from("$sfm-cache/maven/other.jar");
        assert!(
            lockfile
                .validate()
                .unwrap_err()
                .to_string()
                .contains("derived checks disagree")
        );
    }

    #[cfg(unix)]
    #[test]
    fn portable_path_identity_rejects_non_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let invalid = std::ffi::OsStr::from_bytes(b"$sfm-cache/\xff");
        assert!(!portable_paths_equal(
            Path::new(invalid),
            Path::new(invalid)
        ));
    }

    #[test]
    fn bundle_scope_requires_complete_policy() {
        let mut lockfile = fixture();
        lockfile.dependencies[0].components[0]
            .declaration
            .scopes
            .push(DependencyScopeV3::Bundle);
        let error = lockfile
            .validate()
            .expect_err("bundle scope without policy should fail");
        assert!(error.to_string().contains("no bundle policy"));

        lockfile.dependencies[0].components[0].declaration.bundle = Some(BundlePolicyV3 {
            accepted_version_range: "[1,2)".to_string(),
            artifact_version: "1".to_string(),
            is_obfuscated: false,
        });
        lockfile
            .validate()
            .expect("matching policy should validate");
    }

    #[test]
    fn bundle_policy_rejects_mismatch_obfuscation_and_out_of_range_version() {
        let mut lockfile = fixture();
        let declaration = &mut lockfile.dependencies[0].components[0].declaration;
        declaration.scopes.push(DependencyScopeV3::Bundle);
        declaration.bundle = Some(BundlePolicyV3 {
            accepted_version_range: "[1,2)".to_string(),
            artifact_version: "9".to_string(),
            is_obfuscated: false,
        });
        let error = lockfile
            .validate()
            .expect_err("artifact mismatch should fail");
        assert!(error.to_string().contains("does not match"));

        let bundle = lockfile.dependencies[0].components[0]
            .declaration
            .bundle
            .as_mut()
            .expect("bundle");
        bundle.artifact_version = "1".to_string();
        bundle.accepted_version_range = "[2,3)".to_string();
        let error = lockfile.validate().expect_err("range mismatch should fail");
        assert!(error.to_string().contains("outside") || error.to_string().contains("below"));

        let bundle = lockfile.dependencies[0].components[0]
            .declaration
            .bundle
            .as_mut()
            .expect("bundle");
        bundle.accepted_version_range = "[1,2)".to_string();
        bundle.is_obfuscated = true;
        let error = lockfile
            .validate()
            .expect_err("obfuscated plain bundle should fail");
        assert!(error.to_string().contains("is_obfuscated=false"));
    }

    #[test]
    fn restricted_maven_range_compares_numeric_segments() {
        validate_restricted_maven_range("[1.2,1.11)", "1.10")
            .expect("numeric version must lie inside range");
        validate_restricted_maven_range("[4.13.1]", "4.13.1").expect("exact restricted range");
        let error = validate_restricted_maven_range("[1.2,1.10)", "1.10")
            .expect_err("exclusive upper bound");
        assert!(error.to_string().contains("above"));
    }

    #[test]
    fn bundle_components_must_have_unique_nested_output_paths() {
        let mut lockfile = fixture();
        for (index, group) in ["one", "two"].into_iter().enumerate() {
            let component = &mut lockfile.dependencies[index].components[0];
            component.declaration.scopes.push(DependencyScopeV3::Bundle);
            component.declaration.bundle = Some(BundlePolicyV3 {
                accepted_version_range: "[1]".to_string(),
                artifact_version: "1".to_string(),
                is_obfuscated: false,
            });
            component.derived_checks.resolved_coordinate = Some(format!("{group}:shared:1"));
        }
        let error = lockfile
            .validate()
            .expect_err("duplicate nested filenames must fail");
        assert!(error.to_string().contains("duplicate nested path"));
    }
}
