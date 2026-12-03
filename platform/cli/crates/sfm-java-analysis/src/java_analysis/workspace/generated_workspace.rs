use super::super::JavaAnalysisContextOutput;
use super::super::JavaClasspathMode;
use super::super::JavaSourceExclusionOutput;
use super::super::JdkSourceDomainState;
use super::super::read_version_source_excludes;
use super::analysis_context::context;
use super::analysis_context::fingerprint;
use super::catalog_roots::collect_catalog_roots_with_resolver;
use super::catalog_roots::declared_source_set_outputs;
use super::custom_workspace::collect_custom_workspace;
use super::java_release::read_java_release;
use super::java_source_workspace::JavaSourceWorkspace;
use super::source_inventory::deduplicate_files;
use crate::cancellation::CancellationToken;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::select_project_source_cache;
use crate::java_source_catalog::JAVA_SOURCE_CATALOG;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_catalog::CoreCatalog;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

impl JavaSourceWorkspace {
    /// Collect Java sources from one generated standalone Gradle
    /// root without selecting a version branch or resolving dependencies.
    ///
    /// # Errors
    ///
    /// Returns an error when the checkout catalog, Java toolchain, or
    /// projected source roots cannot be read.
    pub fn resolve_generated_project(
        host: &MinecraftToolchainEnvironment,
        project_root: &Path,
    ) -> eyre::Result<Self> {
        Self::resolve_generated_project_with_java_home(host, project_root, None)
    }

    /// Resolve a generated project using an explicitly selected exact-major
    /// JDK when requested by the caller.
    ///
    /// # Errors
    ///
    /// Returns an error when the generated root or Java sources cannot be read.
    pub fn resolve_generated_project_with_java_home(
        host: &MinecraftToolchainEnvironment,
        project_root: &Path,
        java_home: Option<&Path>,
    ) -> eyre::Result<Self> {
        eyre::ensure!(
            project_root.is_dir(),
            "Failed to resolve generated project root {}",
            project_root.display()
        );
        let selected = select_project_source_cache(project_root, None, &CancellationToken::new())?;
        let source_cache_root = &selected.home().0;
        let jdk_cache_root = source_cache_root.join("minecraft-toolchain").join("jbrsdk");
        Self::resolve_generated_project_with_cache(
            host,
            project_root,
            &jdk_cache_root,
            source_cache_root,
            java_home,
        )
    }

    /// # Errors
    /// Returns an error if the generated project, JDK, or source roots cannot be resolved.
    pub fn resolve_generated_project_with_cache(
        host: &MinecraftToolchainEnvironment,
        project_root: &Path,
        jdk_cache_root: &Path,
        source_cache_root: &Path,
        java_home: Option<&Path>,
    ) -> eyre::Result<Self> {
        let project_root = dunce::canonicalize(project_root).wrap_err_with(|| {
            format!(
                "Failed to resolve generated project root {}",
                project_root.display()
            )
        })?;
        let (catalog_context, key) = CoreCatalog::for_project(&project_root)?;
        let projection = catalog_context.context(&key)?;
        eyre::ensure!(
            project_root.join("settings.gradle").is_file(),
            "Generated project root {} has no settings.gradle",
            project_root.display(),
        );
        let minecraft_version = projection.minecraft_version.clone();
        let java_release = read_java_release(&project_root, &minecraft_version)?;
        let catalog = JAVA_SOURCE_CATALOG;
        catalog.validate()?;

        let mut exclusions = Vec::new();
        let mut excludes_by_set = BTreeMap::new();
        // The project has already applied feature projection. Only its
        // version-specific source exclusions still constrain this inventory.
        for source_set in catalog.source_sets {
            let excludes =
                read_version_source_excludes(&project_root, &minecraft_version, source_set.id)?;
            exclusions.extend(excludes.iter().map(|path| JavaSourceExclusionOutput {
                source_set: source_set.id.to_owned(),
                path: path.clone(),
                origin: "version-source-excludes".to_owned(),
            }));
            excludes_by_set.insert(source_set.id.to_owned(), excludes);
        }
        let mut roots = Vec::new();
        let mut root_authorities = Vec::new();
        let mut files = Vec::new();
        collect_catalog_roots_with_resolver(
            catalog,
            &project_root,
            &excludes_by_set,
            &mut roots,
            &mut root_authorities,
            &mut files,
            |declaration| {
                if declaration.id == "generated-antlr-main" {
                    project_root.join("build/generated-src/antlr/main")
                } else {
                    declaration.resolve(&project_root)
                }
            },
        )?;
        deduplicate_files(&mut files)?;
        root_authorities.sort_by(|left, right| left.root_id.cmp(&right.root_id));
        let mut context = context(
            &format!("project:{key}"),
            &minecraft_version,
            &java_release,
            roots,
            declared_source_set_outputs(catalog),
            exclusions,
            JavaClasspathMode::Isolated,
            fingerprint(["isolated"]),
            &files,
        );
        apply_named_projection_identity(&mut context, &projection)?;
        let mut workspace = Self {
            context,
            root_authorities,
            files,
            diagnostics: Vec::new(),
            classpath_entries: Vec::new(),
            jdk_sources: JdkSourceDomainState::Disabled,
        };
        let jdk_sources = JdkSourceDomainState::resolve_generated_project(
            host,
            &java_release,
            &project_root,
            jdk_cache_root,
            source_cache_root,
            java_home,
        )?;
        jdk_sources.apply_to_context(&mut workspace.context);
        workspace.diagnostics.extend(jdk_sources.diagnostics());
        workspace.jdk_sources = jdk_sources;
        Ok(workspace)
    }

    /// Index locked dependency source roots in a generated projection's Java
    /// context. This never consults a historical version branch or its lock.
    /// # Errors
    /// Returns an error if the selected dependency source roots cannot be resolved.
    pub fn resolve_generated_dependency_roots(
        host: &MinecraftToolchainEnvironment,
        project_root: &Path,
        source_roots: &[PathBuf],
        source_cache_root: &Path,
        java_home: Option<&Path>,
    ) -> eyre::Result<Self> {
        let jdk_cache = source_cache_root.join("minecraft-toolchain").join("jbrsdk");
        let generated = Self::resolve_generated_project_with_cache(
            host,
            project_root,
            &jdk_cache,
            source_cache_root,
            java_home,
        )?;
        let mut workspace = collect_custom_workspace(
            &generated.context.branch,
            &generated.context.minecraft_version,
            &generated.context.java_release,
            source_roots,
            project_root,
            JavaClasspathMode::Isolated,
            Vec::new(),
            fingerprint(["isolated"]),
        )?;
        workspace.context.index_fingerprint = fingerprint([
            generated.context.index_fingerprint.as_str(),
            workspace.context.index_fingerprint.as_str(),
        ]);
        workspace.context.jdk.clone_from(&generated.context.jdk);
        workspace.jdk_sources = generated.jdk_sources;
        workspace.diagnostics = generated.diagnostics;
        Ok(workspace)
    }
}

// Keep legacy reports byte-compatible, while named projections and explicit
// feature contexts never share a worker/index identity just because their
// current source paths happen to be identical. The validated catalog, not the
// directory name or inferred branch, supplies this read-only identity.
fn apply_named_projection_identity(
    context: &mut JavaAnalysisContextOutput,
    projection: &ProjectionContext,
) -> eyre::Result<()> {
    let identity = facet_json::to_string(projection)?;
    context.branch = format!("project:{}", projection.projection_key);
    context.index_fingerprint = fingerprint([
        "sfm:catalog_java_workspace@2",
        context.index_fingerprint.as_str(),
        identity.as_str(),
    ]);
    Ok(())
}
