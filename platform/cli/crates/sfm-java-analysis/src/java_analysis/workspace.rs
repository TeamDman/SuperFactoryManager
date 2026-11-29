use super::JavaAnalysisContextOutput;
use super::JavaAnalysisDiagnosticOutput;
use super::JavaClasspathMode;
use super::JavaSourceExclusionOutput;
use super::JavaSourceRootKind;
use super::JavaSourceRootOutput;
use super::JavaSourceSetOutput;
use super::JdkSourceDomainState;
use super::is_excluded_java_source;
use super::read_version_source_excludes;
use crate::branch_targets::select_single_worktree_target;
use crate::cancellation::CancellationToken;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::select_project_source_cache;
use crate::java_source_catalog::CatalogJavaSourceRootKind;
use crate::java_source_catalog::JAVA_SOURCE_CATALOG;
use crate::java_source_catalog::JavaSourceCatalog;
use crate::java_source_catalog::JavaSourceRootDeclaration;
use crate::paths::AppHome;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::toolchain_lockfile_schema::read_current;
use crate::toolchain_lockfile_schema::read_profile_source_excludes;
use eyre::Context as _;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::gradle_inputs::java_toolchain_script_path;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::mem::take;
use std::path::Path;
use std::path::PathBuf;

pub const JAVA_PARSER_FINGERPRINT: &str = "arborium-java/2.18.1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaSourceFile {
    pub absolute_path: PathBuf,
    pub root_id: String,
    pub root_relative_path: String,
    pub report_path: String,
    pub source_set: String,
    /// Request-scoped current text. Ordinary workspaces read `absolute_path`;
    /// editor-location requests may replace exactly one document without
    /// mutating the source tree.
    pub source_override: Option<String>,
}

/// Filesystem authority corresponding one-to-one with a public source-root
/// projection. This stays out of ordinary reports so absolute paths are only
/// disclosed by explicitly local worker handshakes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaSourceRootAuthority {
    pub root_id: String,
    pub source_set: String,
    pub canonical_absolute_path: PathBuf,
    pub report_root_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaSourceWorkspace {
    pub context: JavaAnalysisContextOutput,
    /// Ordered identically to `context.source_roots`.
    pub root_authorities: Vec<JavaSourceRootAuthority>,
    pub files: Vec<JavaSourceFile>,
    pub diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
    /// Stable lockfile identities only. These are evidence for branch-mode
    /// resolution, not an instruction to acquire or build missing artifacts.
    pub classpath_entries: Vec<String>,
    pub(crate) jdk_sources: JdkSourceDomainState,
}

impl JavaSourceWorkspace {
    /// Resolve the branch context and collect every selected Java source file
    /// without invoking Gradle, javac, dependency acquisition, or a build.
    ///
    /// # Errors
    ///
    /// Returns an error when branch selection, lockfile/toolchain context, or
    /// source-root discovery fails.
    pub fn resolve(
        host: &MinecraftToolchainEnvironment,
        branch: BranchSelector,
        source_roots: &[PathBuf],
        classpath_mode: JavaClasspathMode,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> eyre::Result<Self> {
        let target = select_single_worktree_target(&branch.into_query(app_home)?, app_home)?;
        let resolved_branch = target.branch.to_string();
        let minecraft_version = target
            .mc_version
            .as_ref()
            .ok_or_else(|| eyre::eyre!("branch `{}` has no Minecraft version", target.branch))?
            .as_str()
            .to_owned();
        let worktree = target.worktree_path.as_path();
        let minecraft_dir = worktree.join("platform").join("minecraft");
        ensure_legacy_analysis_worktree(worktree)?;
        let java_release = read_java_release(&minecraft_dir, &minecraft_version)?;

        let (classpath_entries, classpath_fingerprint) = match classpath_mode {
            JavaClasspathMode::Branch => branch_classpath_context(&minecraft_dir)?,
            JavaClasspathMode::Isolated => (Vec::new(), fingerprint(["isolated"])),
        };

        let mut workspace = if source_roots.is_empty() {
            collect_branch_workspace_with_catalog(
                &resolved_branch,
                worktree,
                &minecraft_dir,
                &minecraft_version,
                &java_release,
                classpath_mode,
                classpath_entries,
                classpath_fingerprint,
                JAVA_SOURCE_CATALOG,
            )?
        } else {
            collect_custom_workspace(
                &resolved_branch,
                &minecraft_version,
                &java_release,
                source_roots,
                invocation_dir,
                classpath_mode,
                classpath_entries,
                classpath_fingerprint,
            )?
        };
        let jdk_sources = JdkSourceDomainState::resolve(
            host,
            &java_release,
            &resolved_branch,
            &minecraft_version,
            &minecraft_dir,
        );
        jdk_sources.apply_to_context(&mut workspace.context);
        workspace.diagnostics.extend(jdk_sources.diagnostics());
        workspace.jdk_sources = jdk_sources;
        workspace.files.sort_by(|left, right| {
            left.report_path
                .cmp(&right.report_path)
                .then(left.source_set.cmp(&right.source_set))
        });
        Ok(workspace)
    }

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

    #[must_use]
    pub fn is_visible(&self, from: &str, target: &str) -> bool {
        self.context
            .source_sets
            .iter()
            .find(|source_set| source_set.id == from)
            .is_some_and(|source_set| {
                source_set
                    .visible_source_sets
                    .iter()
                    .any(|visible| visible == target)
            })
    }

    /// Resolve a source without joining caller text onto a filesystem root.
    /// Exact report paths win; otherwise a unique root-relative path is
    /// accepted.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is empty, escapes a root, is absent, or
    /// is ambiguous across selected roots.
    pub fn source_file(&self, source_path: &str) -> eyre::Result<&JavaSourceFile> {
        let source_path = normalize_requested_source_path(source_path)?;
        let exact = self
            .files
            .iter()
            .filter(|file| file.report_path == source_path)
            .collect::<Vec<_>>();
        match exact.as_slice() {
            [file] => return Ok(file),
            [] => {}
            _ => {
                eyre::bail!("Java source path `{source_path}` matched multiple report paths");
            }
        }

        let relative = self
            .files
            .iter()
            .filter(|file| file.root_relative_path == source_path)
            .collect::<Vec<_>>();
        match relative.as_slice() {
            [file] => Ok(file),
            [] => {
                eyre::bail!("Java source path `{source_path}` is not in the selected workspace");
            }
            files => {
                let matches = files
                    .iter()
                    .map(|file| {
                        format!(
                            "{} ({}, {})",
                            file.report_path, file.root_id, file.source_set
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                eyre::bail!(
                    "Java source path `{source_path}` is ambiguous across roots: {matches}. Pass an exact report path or a single --source-root"
                );
            }
        }
    }

    /// Resolve the public location-query grammar strictly as a source-root
    /// relative path. An optional root ID disambiguates identical relative
    /// paths without overloading the argument with report-path semantics.
    ///
    /// # Errors
    ///
    /// Returns an error when the path is malformed, absent, or ambiguous.
    pub fn source_file_at(
        &self,
        root_id: Option<&str>,
        root_relative_path: &str,
    ) -> eyre::Result<&JavaSourceFile> {
        let relative = normalize_requested_source_path(root_relative_path)?;
        let matches = self
            .files
            .iter()
            .filter(|file| {
                file.root_relative_path == relative
                    && root_id.is_none_or(|requested| file.root_id == requested)
            })
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [file] => Ok(file),
            [] => {
                if let Some(root_id) = root_id {
                    eyre::bail!(
                        "Java source `{root_id}:{relative}` is not in the selected workspace"
                    );
                }
                eyre::bail!("Java source path `{relative}` is not in the selected workspace");
            }
            files => {
                let roots = files
                    .iter()
                    .map(|file| file.root_id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                eyre::bail!(
                    "Java source path `{relative}` is ambiguous across roots [{roots}]; pass --source-root-id"
                );
            }
        }
    }

    /// Replace one exact workspace document with immutable caller-supplied
    /// text for this analysis snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error when the root-relative identity is absent or not
    /// unique.
    pub fn with_source_overlay(
        mut self,
        root_id: &str,
        root_relative_path: &str,
        source: String,
    ) -> eyre::Result<Self> {
        let relative = normalize_requested_source_path(root_relative_path)?;
        let matches = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.root_id == root_id && file.root_relative_path == relative)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let [index] = matches.as_slice() else {
            eyre::bail!(
                "Java source `{root_id}:{relative}` matched {} workspace files",
                matches.len()
            );
        };
        self.files[*index].source_override = Some(source);
        Ok(self)
    }
}

/// Branch selection is reserved for historical worktrees. Current catalog
/// checkouts require an exact generated projection, never the adjacent flat tree.
fn ensure_legacy_analysis_worktree(worktree: &Path) -> eyre::Result<()> {
    let catalog = worktree.join(CATALOG_PATH);
    eyre::ensure!(
        !catalog.try_exists()?,
        "branch Java analysis cannot read a catalog checkout's legacy source tree; select an exact projection with --project-root"
    );
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "branch resolution passes one explicit immutable analysis context"
)]
fn collect_branch_workspace_with_catalog(
    branch: &str,
    worktree: &Path,
    minecraft_dir: &Path,
    minecraft_version: &str,
    java_release: &str,
    classpath_mode: JavaClasspathMode,
    classpath_entries: Vec<String>,
    classpath_fingerprint: String,
    catalog: JavaSourceCatalog,
) -> eyre::Result<JavaSourceWorkspace> {
    catalog.validate()?;
    let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
    let lockfile_text = fs::read_to_string(&lockfile_path)
        .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
    let feature_excludes = read_profile_source_excludes(&lockfile_text, "rust-toolchain")?;
    let mut feature_excludes_by_set = BTreeMap::<String, Vec<String>>::new();
    for (source_set, path) in &feature_excludes {
        feature_excludes_by_set
            .entry(normalize_source_set_id(source_set)?)
            .or_default()
            .push(normalize_slashes(path));
    }

    let mut roots = Vec::new();
    let mut root_authorities = Vec::new();
    let mut exclusions = Vec::new();
    let mut files = Vec::new();
    let mut excludes_by_set = BTreeMap::<String, Vec<String>>::new();
    for source_set in catalog.source_sets {
        let mut excludes =
            read_version_source_excludes(minecraft_dir, minecraft_version, source_set.id)?;
        for path in &excludes {
            exclusions.push(JavaSourceExclusionOutput {
                source_set: source_set.id.to_owned(),
                path: path.clone(),
                origin: "version-source-excludes".to_owned(),
            });
        }
        if let Some(feature) = feature_excludes_by_set.get(source_set.id) {
            for path in feature {
                exclusions.push(JavaSourceExclusionOutput {
                    source_set: source_set.id.to_owned(),
                    path: path.clone(),
                    origin: "inactive-lockfile-feature".to_owned(),
                });
            }
            excludes.extend(feature.iter().cloned());
        }
        excludes.sort();
        excludes.dedup();
        excludes_by_set.insert(source_set.id.to_owned(), excludes);
    }

    collect_catalog_roots(
        catalog,
        minecraft_dir,
        worktree,
        &excludes_by_set,
        &mut roots,
        &mut root_authorities,
        &mut files,
    )?;

    exclusions.sort();
    deduplicate_files(&mut files)?;
    root_authorities.sort_by(|left, right| left.root_id.cmp(&right.root_id));
    let context = context(
        branch,
        minecraft_version,
        java_release,
        roots,
        declared_source_set_outputs(catalog),
        exclusions,
        classpath_mode,
        classpath_fingerprint,
        &files,
    );
    Ok(JavaSourceWorkspace {
        context,
        root_authorities,
        files,
        diagnostics: Vec::new(),
        classpath_entries,
        jdk_sources: JdkSourceDomainState::Disabled,
    })
}

fn collect_catalog_roots(
    catalog: JavaSourceCatalog,
    minecraft_dir: &Path,
    worktree: &Path,
    excludes_by_set: &BTreeMap<String, Vec<String>>,
    roots: &mut Vec<JavaSourceRootOutput>,
    root_authorities: &mut Vec<JavaSourceRootAuthority>,
    files: &mut Vec<JavaSourceFile>,
) -> eyre::Result<()> {
    collect_catalog_roots_with_resolver(
        catalog,
        worktree,
        excludes_by_set,
        roots,
        root_authorities,
        files,
        |declaration| declaration.resolve(minecraft_dir),
    )
}

fn collect_catalog_roots_with_resolver(
    catalog: JavaSourceCatalog,
    report_base: &Path,
    excludes_by_set: &BTreeMap<String, Vec<String>>,
    roots: &mut Vec<JavaSourceRootOutput>,
    root_authorities: &mut Vec<JavaSourceRootAuthority>,
    files: &mut Vec<JavaSourceFile>,
    resolve_root: impl Fn(JavaSourceRootDeclaration) -> PathBuf,
) -> eyre::Result<()> {
    for declaration in catalog.roots {
        let root = resolve_root(*declaration);
        let report_root_path = worktree_relative(report_base, &root);
        root_authorities.push(JavaSourceRootAuthority {
            root_id: declaration.id.to_owned(),
            source_set: declaration.source_set.to_owned(),
            canonical_absolute_path: canonical_absolute_path(&root)?,
            report_root_path: report_root_path.clone(),
        });
        roots.push(root_output(
            declaration.id.to_owned(),
            declaration.source_set,
            report_root_path,
            match declaration.kind {
                CatalogJavaSourceRootKind::Declared => JavaSourceRootKind::Declared,
                CatalogJavaSourceRootKind::Generated => JavaSourceRootKind::Generated,
            },
            root.is_dir(),
        ));
        let excludes = declaration
            .honors_source_excludes
            .then(|| excludes_by_set.get(declaration.source_set))
            .flatten()
            .map_or(&[][..], Vec::as_slice);
        collect_files(
            &root,
            report_base,
            declaration.id,
            declaration.source_set,
            excludes,
            files,
        )?;
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "custom-root resolution passes one explicit immutable analysis context"
)]
fn collect_custom_workspace(
    branch: &str,
    minecraft_version: &str,
    java_release: &str,
    source_roots: &[PathBuf],
    invocation_dir: &Path,
    classpath_mode: JavaClasspathMode,
    classpath_entries: Vec<String>,
    classpath_fingerprint: String,
) -> eyre::Result<JavaSourceWorkspace> {
    let mut roots = Vec::new();
    let mut root_authorities = Vec::new();
    let mut files = Vec::new();
    let mut selected_source_sets = BTreeSet::new();
    let mut seen_roots = BTreeSet::new();
    for (index, source_root) in source_roots.iter().enumerate() {
        let absolute = if source_root.is_absolute() {
            source_root.clone()
        } else {
            invocation_dir.join(source_root)
        };
        let absolute = dunce::canonicalize(&absolute)
            .wrap_err_with(|| format!("Failed to resolve source root {}", absolute.display()))?;
        if !seen_roots.insert(absolute.clone()) {
            continue;
        }
        let display_root = if source_root.is_absolute() {
            format!("custom-{index}")
        } else {
            normalize_slashes(&source_root.to_string_lossy())
        };
        let source_set = custom_root_source_set(source_root);
        selected_source_sets.insert(source_set.clone());
        roots.push(root_output(
            format!("custom-{index}"),
            &source_set,
            display_root.clone(),
            JavaSourceRootKind::Custom,
            true,
        ));
        root_authorities.push(JavaSourceRootAuthority {
            root_id: format!("custom-{index}"),
            source_set: source_set.clone(),
            canonical_absolute_path: absolute.clone(),
            report_root_path: display_root.clone(),
        });
        collect_files_with_prefix(
            &absolute,
            &display_root,
            &format!("custom-{index}"),
            &source_set,
            &[],
            &mut files,
        )?;
    }
    deduplicate_files(&mut files)?;
    root_authorities.sort_by(|left, right| left.root_id.cmp(&right.root_id));
    let source_sets = custom_source_set_outputs(&selected_source_sets);
    let context = context(
        branch,
        minecraft_version,
        java_release,
        roots,
        source_sets,
        Vec::new(),
        classpath_mode,
        classpath_fingerprint,
        &files,
    );
    Ok(JavaSourceWorkspace {
        context,
        root_authorities,
        files,
        diagnostics: Vec::new(),
        classpath_entries,
        jdk_sources: JdkSourceDomainState::Disabled,
    })
}

fn custom_root_source_set(root: &Path) -> String {
    let is_java_root = root
        .file_name()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("java"));
    let candidate = is_java_root
        .then(|| root.parent()?.file_name()?.to_str())
        .flatten();
    candidate
        .and_then(|candidate| {
            JAVA_SOURCE_CATALOG
                .source_sets
                .iter()
                .find(|known| candidate.eq_ignore_ascii_case(known.id))
                .map(|known| known.id.to_owned())
        })
        .unwrap_or_else(|| "custom".to_owned())
}

fn custom_source_set_outputs(selected: &BTreeSet<String>) -> Vec<JavaSourceSetOutput> {
    selected
        .iter()
        .map(|id| {
            let visible_source_sets = JAVA_SOURCE_CATALOG.source_set(id).map_or_else(
                || vec![id.clone()],
                |known| {
                    known
                        .visible_source_sets
                        .iter()
                        .filter(|candidate| selected.contains(**candidate))
                        .map(|candidate| (*candidate).to_owned())
                        .collect()
                },
            );
            JavaSourceSetOutput {
                id: id.clone(),
                visible_source_sets,
            }
        })
        .collect()
}

#[expect(
    clippy::too_many_arguments,
    reason = "the versioned report context is assembled at one deterministic boundary"
)]
fn context(
    branch: &str,
    minecraft_version: &str,
    java_release: &str,
    mut roots: Vec<JavaSourceRootOutput>,
    mut source_sets: Vec<JavaSourceSetOutput>,
    mut exclusions: Vec<JavaSourceExclusionOutput>,
    classpath_mode: JavaClasspathMode,
    classpath_fingerprint: String,
    files: &[JavaSourceFile],
) -> JavaAnalysisContextOutput {
    roots.sort_by(|left, right| left.id.cmp(&right.id));
    source_sets.sort_by(|left, right| left.id.cmp(&right.id));
    for source_set in &mut source_sets {
        source_set.visible_source_sets.sort();
        source_set.visible_source_sets.dedup();
    }
    exclusions.sort();
    let workspace_fingerprint = fingerprint(
        files
            .iter()
            .map(|file| format!("{}:{}", file.source_set, file.report_path)),
    );
    JavaAnalysisContextOutput {
        branch: branch.to_owned(),
        minecraft_version: minecraft_version.to_owned(),
        java_release: java_release.to_owned(),
        jdk: format!("java-{java_release}"),
        source_roots: roots,
        source_sets,
        source_exclusions: exclusions,
        classpath_mode,
        classpath_fingerprint,
        parser_fingerprint: JAVA_PARSER_FINGERPRINT.to_owned(),
        index_fingerprint: workspace_fingerprint,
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

fn declared_source_set_outputs(catalog: JavaSourceCatalog) -> Vec<JavaSourceSetOutput> {
    catalog
        .source_sets
        .iter()
        .map(|source_set| JavaSourceSetOutput {
            id: source_set.id.to_owned(),
            visible_source_sets: source_set
                .visible_source_sets
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
        })
        .collect()
}

fn branch_classpath_context(minecraft_dir: &Path) -> eyre::Result<(Vec<String>, String)> {
    let lockfile_path = minecraft_dir.join("sfm-toolchain.lock.json");
    let input = fs::read_to_string(&lockfile_path)
        .wrap_err_with(|| format!("Failed to read {}", lockfile_path.display()))?;
    let lockfile = read_current(&input)?;
    let mut entries = lockfile
        .artifacts
        .iter()
        .map(|artifact| format!("{}@{}", artifact.id, artifact.hash))
        .collect::<Vec<_>>();
    entries.sort();
    entries.dedup();
    let fingerprint = fingerprint(entries.iter().map(String::as_str));
    Ok((entries, fingerprint))
}

fn collect_files(
    root: &Path,
    report_base: &Path,
    root_id: &str,
    source_set: &str,
    excludes: &[String],
    output: &mut Vec<JavaSourceFile>,
) -> eyre::Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.wrap_err_with(|| format!("Failed to walk {}", root.display()))?;
        if !entry.file_type().is_file()
            || entry.path().extension().and_then(|value| value.to_str()) != Some("java")
        {
            continue;
        }
        let relative_to_root = path_relative(root, entry.path())?;
        if is_excluded_java_source(&relative_to_root, excludes) {
            continue;
        }
        output.push(JavaSourceFile {
            absolute_path: entry.path().to_path_buf(),
            root_id: root_id.to_owned(),
            root_relative_path: relative_to_root,
            report_path: path_relative(report_base, entry.path())?,
            source_set: source_set.to_owned(),
            source_override: None,
        });
    }
    Ok(())
}

fn collect_files_with_prefix(
    root: &Path,
    report_prefix: &str,
    root_id: &str,
    source_set: &str,
    excludes: &[String],
    output: &mut Vec<JavaSourceFile>,
) -> eyre::Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.wrap_err_with(|| format!("Failed to walk {}", root.display()))?;
        if !entry.file_type().is_file()
            || entry.path().extension().and_then(|value| value.to_str()) != Some("java")
        {
            continue;
        }
        let relative = path_relative(root, entry.path())?;
        if is_excluded_java_source(&relative, excludes) {
            continue;
        }
        output.push(JavaSourceFile {
            absolute_path: entry.path().to_path_buf(),
            root_id: root_id.to_owned(),
            root_relative_path: relative.clone(),
            report_path: format!("{}/{relative}", report_prefix.trim_end_matches('/')),
            source_set: source_set.to_owned(),
            source_override: None,
        });
    }
    Ok(())
}

fn deduplicate_files(files: &mut Vec<JavaSourceFile>) -> eyre::Result<()> {
    let mut unique = BTreeMap::<PathBuf, JavaSourceFile>::new();
    for file in take(files) {
        match unique.get_mut(&file.absolute_path) {
            Some(existing) if existing.source_set != file.source_set => {
                eyre::bail!(
                    "Java source {} was assigned to conflicting source sets `{}` and `{}`",
                    file.absolute_path.display(),
                    existing.source_set,
                    file.source_set
                );
            }
            Some(existing) if file.report_path < existing.report_path => *existing = file,
            Some(_) => {}
            None => {
                unique.insert(file.absolute_path.clone(), file);
            }
        }
    }
    files.extend(unique.into_values());
    files.sort_by(|left, right| {
        left.report_path
            .cmp(&right.report_path)
            .then(left.source_set.cmp(&right.source_set))
    });
    Ok(())
}

fn root_output(
    id: String,
    source_set: &str,
    path: String,
    kind: JavaSourceRootKind,
    exists: bool,
) -> JavaSourceRootOutput {
    JavaSourceRootOutput {
        id,
        source_set: source_set.to_owned(),
        path,
        kind,
        exists,
    }
}

/// Resolve an absolute, symlink-normalized path even when the final generated
/// source directory does not exist yet. The nearest existing ancestor is
/// canonicalized before the missing suffix is appended.
fn canonical_absolute_path(path: &Path) -> eyre::Result<PathBuf> {
    let mut existing = path;
    let mut missing = Vec::new();
    while !existing.exists() {
        let name = existing.file_name().ok_or_else(|| {
            eyre::eyre!("Could not find an existing ancestor for {}", path.display())
        })?;
        missing.push(name.to_os_string());
        existing = existing.parent().ok_or_else(|| {
            eyre::eyre!("Could not find an existing ancestor for {}", path.display())
        })?;
    }
    let mut canonical = dunce::canonicalize(existing).wrap_err_with(|| {
        format!(
            "Failed to canonicalize source root ancestor {}",
            existing.display()
        )
    })?;
    for component in missing.into_iter().rev() {
        canonical.push(component);
    }
    Ok(canonical)
}

fn read_java_release(minecraft_dir: &Path, minecraft_version: &str) -> eyre::Result<String> {
    let path = java_toolchain_script_path(minecraft_dir, minecraft_version)?;
    let input =
        fs::read_to_string(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let marker = "JavaLanguageVersion.of(";
    let start = input
        .find(marker)
        .ok_or_else(|| eyre::eyre!("{} does not declare JavaLanguageVersion.of", path.display()))?
        + marker.len();
    let tail = &input[start..];
    let end = tail.find(')').ok_or_else(|| {
        eyre::eyre!(
            "{} has an unterminated Java language version",
            path.display()
        )
    })?;
    let release = tail[..end].trim();
    if release.is_empty() || !release.chars().all(|character| character.is_ascii_digit()) {
        eyre::bail!(
            "{} has invalid Java language version `{release}`",
            path.display()
        );
    }
    Ok(release.to_owned())
}

fn normalize_source_set_id(value: &str) -> eyre::Result<String> {
    let value = value.strip_suffix("-java").unwrap_or(value);
    if JAVA_SOURCE_CATALOG.source_set(value).is_some() {
        Ok(value.to_owned())
    } else {
        eyre::bail!("lockfile feature references unknown Java source set `{value}`");
    }
}

fn worktree_relative(worktree: &Path, path: &Path) -> String {
    path.strip_prefix(worktree).map_or_else(
        |_| normalize_slashes(&path.to_string_lossy()),
        |relative| normalize_slashes(&relative.to_string_lossy()),
    )
}

fn path_relative(root: &Path, path: &Path) -> eyre::Result<String> {
    let relative = path
        .strip_prefix(root)
        .wrap_err_with(|| format!("{} is not beneath {}", path.display(), root.display()))?;
    Ok(normalize_slashes(&relative.to_string_lossy()))
}

fn normalize_slashes(value: &str) -> String {
    value.replace('\\', "/")
}

fn normalize_requested_source_path(value: &str) -> eyre::Result<String> {
    let value = normalize_slashes(value.trim());
    if value.is_empty() {
        eyre::bail!("Java source path cannot be empty");
    }
    if value.starts_with('/')
        || value
            .split('/')
            .any(|segment| segment.is_empty() || matches!(segment, "." | ".."))
    {
        eyre::bail!("Java source path `{value}` is not a normalized relative path");
    }
    Ok(value)
}

fn fingerprint(values: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let mut hasher = blake3::Hasher::new();
    for value in values {
        let value = value.as_ref().as_bytes();
        hasher.update(&(value.len() as u64).to_le_bytes());
        hasher.update(value);
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java_analysis::JavaSymbolGlob;
    use crate::java_analysis::JavaSymbolIndex;
    use crate::java_source_catalog::JavaBuildSourceGroup;
    use crate::java_source_catalog::JavaSourceSetDeclaration;
    use crate::source_projection::core_catalog::fixture_catalog_json;
    use crate::source_projection::projection_definition::ProjectionDefinition;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
    use crate::source_projection::projection_definitions::ProjectionDefinitions;
    use crate::source_projection::projection_environment::ProjectionEnvironment;
    use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
    use crate::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
    use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
    use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
    use sha2::Digest as _;
    use sha2::Sha512;
    use std::io::Cursor;
    use std::io::Write as _;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn all_twenty_named_generated_workspaces_keep_distinct_catalog_identities() -> eyre::Result<()>
    {
        let temporary = tempfile::tempdir()?;
        let mut identities = BTreeSet::new();
        for (target, minecraft_version) in SUPPORTED_TARGETS {
            let java_release = match target {
                "26.1.2" => "25",
                "1.21.0" | "1.21.1" => "21",
                _ => "17",
            };
            for environment in [ProjectionEnvironment::Release, ProjectionEnvironment::Dev] {
                let key = format!("explicit/{}/mc-{target}", environment.as_str());
                let root = temporary
                    .path()
                    .join("platform/minecraft/projections")
                    .join(&key);
                write_workspace_catalog(
                    temporary.path(),
                    &key,
                    minecraft_version,
                    environment,
                    false,
                )?;
                write_named_workspace_fixture(&root, minecraft_version, java_release)?;
                let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
                    &Default::default(),
                    &root,
                    &temporary.path().join("empty-jdk-cache"),
                    &temporary.path().join("isolated-source-cache"),
                    None,
                )?;
                assert_eq!(workspace.context.branch, format!("project:{key}"));
                assert_eq!(workspace.context.minecraft_version, minecraft_version);
                assert_eq!(workspace.context.java_release, java_release);
                assert_eq!(
                    workspace.context.classpath_mode,
                    JavaClasspathMode::Isolated
                );
                assert!(workspace.classpath_entries.is_empty());
                assert_eq!(workspace.files.len(), 1);
                assert!(identities.insert(workspace.context.index_fingerprint));
            }
        }
        assert_eq!(identities.len(), 20);
        Ok(())
    }

    #[test]
    fn named_workspace_context_revision_and_environment_invalidate_index_identity()
    -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let key = "arbitrary/nested/context";
        let root = temporary
            .path()
            .join("platform/minecraft/projections")
            .join(key);
        let mut identities = BTreeSet::new();
        for (environment, feature) in [
            (ProjectionEnvironment::Release, false),
            (ProjectionEnvironment::Dev, false),
            (ProjectionEnvironment::Dev, true),
        ] {
            write_workspace_catalog(temporary.path(), key, "1.19.2", environment, feature)?;
            write_named_workspace_fixture(&root, "1.19.2", "17")?;
            let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
                &Default::default(),
                &root,
                &temporary.path().join("empty-jdk-cache"),
                &temporary.path().join("isolated-source-cache"),
                None,
            )?;
            assert_eq!(workspace.context.branch, "project:arbitrary/nested/context");
            assert!(identities.insert(workspace.context.index_fingerprint));
        }
        assert_eq!(identities.len(), 3);
        Ok(())
    }

    fn write_named_workspace_fixture(
        root: &Path,
        minecraft_version: &str,
        java_release: &str,
    ) -> eyre::Result<()> {
        let source = root.join("src/main/java/example");
        let java = root.join("gradle/java-toolchain").join(minecraft_version);
        std::fs::create_dir_all(&source)?;
        std::fs::create_dir_all(&java)?;
        std::fs::write(
            root.join("settings.gradle"),
            "rootProject.name = 'fixture'\n",
        )?;
        std::fs::write(
            java.join("java-toolchain.gradle"),
            format!("JavaLanguageVersion.of({java_release})\n"),
        )?;
        std::fs::write(
            source.join("Example.java"),
            "package example; public class Example {}\n",
        )?;
        Ok(())
    }

    fn write_workspace_catalog(
        repo: &Path,
        key: &str,
        minecraft_version: &str,
        environment: ProjectionEnvironment,
        feature: bool,
    ) -> eyre::Result<()> {
        let path = repo.join(CATALOG_PATH);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let catalog = ProjectionDefinitions(BTreeMap::from([(
            key.to_owned(),
            ProjectionDefinition {
                mod_version: crate::mod_version::ModVersion::parse("4.34.0").unwrap(),
                minecraft_version: minecraft_version.to_owned(),
                oracle: None,
                environment,
                features: if feature {
                    vec!["example".to_owned()]
                } else {
                    vec![]
                },
            },
        )]));
        std::fs::write(
            path,
            fixture_catalog_json(
                &catalog.to_json(&SfmProjectionFeatureRegistry::test_registry(["example"]))?,
                r#"{"example":{"supported_targets":["1.19.2"],"requires":[]}}"#,
            ),
        )?;
        Ok(())
    }

    #[test]
    fn generated_project_workspace_lists_projected_symbols_without_branch_context() {
        let temporary = tempfile::tempdir().expect("temporary generated project");
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/fixture");
        let main_root = project_root.join("src/main/java/example");
        let test_root = project_root.join("src/test/java/example");
        let antlr_root = project_root.join("build/generated-src/antlr/main/example");
        let toolchain_root = project_root.join("gradle");
        std::fs::create_dir_all(&main_root).expect("main source root");
        std::fs::create_dir_all(&test_root).expect("test source root");
        std::fs::create_dir_all(&antlr_root).expect("generated ANTLR source root");
        std::fs::create_dir_all(&toolchain_root).expect("Java toolchain directory");
        std::fs::write(
            project_root.join("settings.gradle"),
            "rootProject.name = 'sfm'\n",
        )
        .expect("Gradle settings");
        write_workspace_catalog(
            temporary.path(),
            "fixture",
            "1.21",
            ProjectionEnvironment::Release,
            false,
        )
        .expect("checkout catalog");
        std::fs::write(
            toolchain_root.join("java-toolchain.gradle"),
            "JavaLanguageVersion.of(21)\n",
        )
        .expect("Java release declaration");
        std::fs::write(
            main_root.join("Example.java"),
            "package example; public class Example { public int value; }",
        )
        .expect("main Java source");
        std::fs::write(
            main_root.join("Skip.java"),
            "package example; public class Skip {}",
        )
        .expect("excluded Java source");
        std::fs::write(
            test_root.join("ExampleTest.java"),
            "package example; public class ExampleTest {}",
        )
        .expect("test Java source");
        std::fs::write(
            antlr_root.join("GeneratedLexer.java"),
            "package example; public class GeneratedLexer {}",
        )
        .expect("generated ANTLR Java source");
        let excludes_path = project_root.join("gradle/source-excludes/main-java.txt");
        std::fs::create_dir_all(excludes_path.parent().expect("excludes parent"))
            .expect("source excludes directory");
        std::fs::write(excludes_path, "example/Skip.java\n").expect("version source excludes");

        let workspace =
            JavaSourceWorkspace::resolve_generated_project(&Default::default(), &project_root)
                .expect("generated workspace");
        assert_eq!(workspace.context.branch, "project:fixture");
        assert_eq!(workspace.context.minecraft_version, "1.21");
        assert_eq!(workspace.context.java_release, "21");
        assert_eq!(
            workspace.context.classpath_mode,
            JavaClasspathMode::Isolated
        );
        assert!(workspace.classpath_entries.is_empty());
        assert!(workspace.context.source_roots.iter().any(|root| {
            root.id == "generated-antlr-main"
                && root.path == "build/generated-src/antlr/main"
                && root.exists
        }));
        assert_eq!(workspace.files.len(), 3);
        assert_eq!(
            workspace
                .files
                .iter()
                .map(|file| file.report_path.as_str())
                .collect::<Vec<_>>(),
            [
                "build/generated-src/antlr/main/example/GeneratedLexer.java",
                "src/main/java/example/Example.java",
                "src/test/java/example/ExampleTest.java",
            ]
        );
        let report = JavaSymbolIndex::build_definitions(&workspace)
            .expect("projected Java declarations")
            .list(&JavaSymbolGlob::new(Some("example.Example".to_owned())));
        assert_eq!(report.definitions.len(), 1);
        assert_eq!(
            report.definitions[0].symbol.canonical_selector(),
            "example.Example"
        );
    }

    #[test]
    fn generated_project_workspace_reports_unavailable_jdk_sources() {
        let temporary = tempfile::tempdir().expect("temporary generated project");
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/fixture");
        let main_root = project_root.join("src/main/java/example");
        let toolchain_root = project_root.join("gradle");
        std::fs::create_dir_all(&main_root).expect("main source root");
        std::fs::create_dir_all(&toolchain_root).expect("Java toolchain directory");
        std::fs::write(
            project_root.join("settings.gradle"),
            "rootProject.name = 'sfm'\n",
        )
        .expect("Gradle settings");
        write_workspace_catalog(
            temporary.path(),
            "fixture",
            "1.21",
            ProjectionEnvironment::Release,
            false,
        )
        .expect("checkout catalog");
        std::fs::write(
            toolchain_root.join("java-toolchain.gradle"),
            "JavaLanguageVersion.of(21)\n",
        )
        .expect("Java release declaration");
        std::fs::write(
            main_root.join("Example.java"),
            "package example; public class Example { String name; }",
        )
        .expect("main Java source");

        let workspace =
            JavaSourceWorkspace::resolve_generated_project(&Default::default(), &project_root)
                .expect("generated workspace remains usable without cached JDK sources");
        assert!(
            workspace
                .context
                .source_roots
                .iter()
                .any(|root| { root.kind == JavaSourceRootKind::Jdk && !root.exists })
        );
        assert!(
            workspace
                .diagnostics
                .iter()
                .any(|diagnostic| { diagnostic.code == "java.jdk-source-unavailable" })
        );
    }

    #[test]
    fn generated_project_workspace_resolves_string_from_exact_cached_jdk_pin() {
        let temporary = tempfile::tempdir().expect("temporary generated project");
        let (project_root, jdk_cache_root, source_cache_root) =
            pinned_project_fixture(&temporary, true);
        let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
            &Default::default(),
            &project_root,
            &jdk_cache_root,
            &source_cache_root,
            None,
        )
        .expect("generated workspace with cached pinned JDK");

        assert!(workspace.diagnostics.is_empty());
        assert!(workspace.classpath_entries.is_empty());
        assert!(workspace.context.source_roots.iter().any(|root| {
            root.kind == JavaSourceRootKind::Jdk && root.exists && root.source_set == "jdk:java-21"
        }));
        assert!(workspace.is_visible("main", "jdk:java-21"));
        let report = JavaSymbolIndex::build_definitions(&workspace)
            .expect("project and JDK declarations")
            .list(&JavaSymbolGlob::new(Some("java.lang.String".to_owned())));
        assert_eq!(report.definitions.len(), 1);
        assert_eq!(
            report.definitions[0].symbol.canonical_selector(),
            "java.lang.String"
        );
        assert!(
            report.definitions[0]
                .identifier_span
                .path
                .starts_with("jdk/java-21/")
        );
    }

    #[test]
    fn generated_project_workspace_missing_cached_pin_does_not_use_ambient_jdk() {
        let temporary = tempfile::tempdir().expect("temporary generated project");
        let (project_root, jdk_cache_root, source_cache_root) =
            pinned_project_fixture(&temporary, false);
        let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
            &Default::default(),
            &project_root,
            &jdk_cache_root,
            &source_cache_root,
            None,
        )
        .expect("generated workspace remains usable without cached SDK");

        assert!(
            workspace
                .context
                .source_roots
                .iter()
                .any(|root| { root.kind == JavaSourceRootKind::Jdk && !root.exists })
        );
        assert!(workspace.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "java.jdk-source-unavailable"
                && diagnostic
                    .message
                    .contains("offline mode forbids downloading")
        }));
        let report = JavaSymbolIndex::build_definitions(&workspace)
            .expect("project declarations still indexed")
            .list(&JavaSymbolGlob::new(Some("java.lang.String".to_owned())));
        assert!(report.definitions.is_empty());
    }

    fn pinned_project_fixture(
        temporary: &tempfile::TempDir,
        cache_archive: bool,
    ) -> (PathBuf, PathBuf, PathBuf) {
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/fixture");
        let main_root = project_root.join("src/main/java/example");
        let toolchain_root = project_root.join("gradle");
        std::fs::create_dir_all(&main_root).expect("main source root");
        std::fs::create_dir_all(&toolchain_root).expect("Java toolchain directory");
        std::fs::write(
            project_root.join("settings.gradle"),
            "rootProject.name = 'sfm'\n",
        )
        .expect("Gradle settings");
        write_workspace_catalog(
            temporary.path(),
            "fixture",
            "1.21",
            ProjectionEnvironment::Release,
            false,
        )
        .expect("checkout catalog");
        std::fs::write(
            toolchain_root.join("java-toolchain.gradle"),
            "JavaLanguageVersion.of(21)\n",
        )
        .expect("Java release declaration");
        std::fs::write(
            main_root.join("Example.java"),
            "package example; public class Example { String name; }",
        )
        .expect("main Java source");

        let source_zip = fixture_zip(&[(
            "java.base/java/lang/String.java",
            b"package java.lang; public final class String {}",
        )]);
        let platform = crate::jdk::host_jbrsdk_platform().expect("supported test platform");
        let java_name = if platform.starts_with("windows-") {
            "java.exe"
        } else {
            "java"
        };
        let javac_name = if platform.starts_with("windows-") {
            "javac.exe"
        } else {
            "javac"
        };
        let sdk_java = format!("sdk/bin/{java_name}");
        let sdk_javac = format!("sdk/bin/{javac_name}");
        let sdk_zip = fixture_zip(&[
            (sdk_java.as_str(), b"java"),
            (sdk_javac.as_str(), b"javac"),
            ("sdk/lib/modules", b"modules"),
            ("sdk/lib/src.zip", source_zip.as_slice()),
        ]);
        let digest = format!("{:x}", Sha512::digest(&sdk_zip));
        let version = "21.0.8";
        let build = "b999.1";
        let pin = JdkPinV4 {
            major: 21,
            vendor: "JetBrains".to_owned(),
            version: version.to_owned(),
            build: build.to_owned(),
            flavor: "jbrsdk".to_owned(),
            artifacts: vec![JdkArtifactV4 {
                platform: platform.to_owned(),
                url: format!(
                    "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-{version}-{platform}-{build}.zip"
                ),
                sha512: digest.clone(),
            }],
        };
        let mut lockfile: ArtifactLockfileV4 = facet_json::from_str(include_str!(
            "../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
        ))
        .expect("checked-in v4 lockfile");
        lockfile.jdk_pins = Some(vec![pin]);
        std::fs::write(
            project_root.join("sfm-toolchain.lock.json"),
            lockfile.to_canonical_json().expect("fixture lockfile JSON"),
        )
        .expect("fixture lockfile");

        let jdk_cache_root = temporary.path().join("jdk-cache");
        if cache_archive {
            let archive_dir = jdk_cache_root.join("archives");
            std::fs::create_dir_all(&archive_dir).expect("archive cache");
            std::fs::write(archive_dir.join(format!("{digest}.zip")), sdk_zip)
                .expect("cached pinned SDK ZIP");
        }
        let source_cache_root = temporary.path().join("source-cache");
        (project_root, jdk_cache_root, source_cache_root)
    }

    fn fixture_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("ZIP entry");
            writer.write_all(contents).expect("ZIP content");
        }
        writer.finish().expect("ZIP archive").into_inner()
    }

    #[test]
    fn java_analysis_workspace_visibility_is_directed() {
        let workspace = JavaSourceWorkspace {
            context: context(
                "1.19.2",
                "1.19.2",
                "17",
                Vec::new(),
                declared_source_set_outputs(JAVA_SOURCE_CATALOG),
                Vec::new(),
                JavaClasspathMode::Isolated,
                fingerprint(["isolated"]),
                &[],
            ),
            root_authorities: Vec::new(),
            files: Vec::new(),
            diagnostics: Vec::new(),
            classpath_entries: Vec::new(),
            jdk_sources: JdkSourceDomainState::Disabled,
        };
        assert!(workspace.is_visible("test", "main"));
        assert!(!workspace.is_visible("main", "test"));
        assert!(workspace.is_visible("gametest", "main"));
    }

    #[test]
    fn java_analysis_workspace_custom_roots_are_sorted_and_isolated() {
        let directory = tempfile::tempdir().expect("temporary scenario");
        let source = directory.path().join("source");
        std::fs::create_dir_all(source.join("z")).expect("source directory");
        std::fs::create_dir_all(source.join("a")).expect("source directory");
        std::fs::write(source.join("z/Z.java"), "package z; class Z {}").expect("source file");
        std::fs::write(source.join("a/A.java"), "package a; class A {}").expect("source file");

        let workspace = collect_custom_workspace(
            "1.19.2",
            "1.19.2",
            "17",
            &[PathBuf::from("source")],
            directory.path(),
            JavaClasspathMode::Isolated,
            Vec::new(),
            fingerprint(["isolated"]),
        )
        .expect("custom workspace");
        let paths = workspace
            .files
            .iter()
            .map(|file| file.report_path.as_str())
            .collect::<Vec<_>>();
        assert_eq!(paths, ["source/a/A.java", "source/z/Z.java"]);
        assert!(workspace.classpath_entries.is_empty());
        assert_eq!(
            workspace.context.classpath_mode,
            JavaClasspathMode::Isolated
        );
    }

    #[test]
    fn java_analysis_workspace_rejects_unknown_feature_source_sets() {
        let _error = normalize_source_set_id("mystery-java")
            .expect_err("unknown source set must be rejected");
        assert_eq!(normalize_source_set_id("main-java").expect("known"), "main");
    }

    #[test]
    fn java_analysis_workspace_custom_gradle_roots_retain_source_set_visibility() {
        let selected = BTreeSet::from(["main".to_owned(), "test".to_owned()]);
        let sets = custom_source_set_outputs(&selected);
        let main = sets.iter().find(|set| set.id == "main").expect("main");
        let test = sets.iter().find(|set| set.id == "test").expect("test");
        assert_eq!(main.visible_source_sets, ["main"]);
        assert_eq!(test.visible_source_sets, ["test", "main"]);
        assert_eq!(
            custom_root_source_set(Path::new("source/main/java")),
            "main"
        );
        assert_eq!(
            custom_root_source_set(Path::new("source/arbitrary")),
            "custom"
        );
    }

    #[test]
    fn java_analysis_workspace_deduplicates_repeated_custom_roots() {
        let directory = tempfile::tempdir().expect("temporary scenario");
        let source = directory.path().join("source");
        std::fs::create_dir_all(source.join("example")).expect("source directory");
        std::fs::write(source.join("example/A.java"), "package example; class A {}")
            .expect("source file");
        let workspace = collect_custom_workspace(
            "1.19.2",
            "1.19.2",
            "17",
            &[PathBuf::from("source"), PathBuf::from("source")],
            directory.path(),
            JavaClasspathMode::Isolated,
            Vec::new(),
            fingerprint(["isolated"]),
        )
        .expect("duplicate roots should be idempotent");
        assert_eq!(workspace.files.len(), 1);
        assert_eq!(workspace.context.source_roots.len(), 1);
    }

    #[test]
    fn java_analysis_workspace_resolves_exact_or_unique_document_paths() {
        let directory = tempfile::tempdir().expect("temporary scenario");
        for root in ["source-a", "source-b"] {
            let package = directory.path().join(root).join("example");
            std::fs::create_dir_all(&package).expect("source directory");
            std::fs::write(package.join("A.java"), "package example; class A {}")
                .expect("source file");
        }
        let workspace = collect_custom_workspace(
            "1.19.2",
            "1.19.2",
            "17",
            &[PathBuf::from("source-a"), PathBuf::from("source-b")],
            directory.path(),
            JavaClasspathMode::Isolated,
            Vec::new(),
            fingerprint(["isolated"]),
        )
        .expect("custom workspace");

        let _ = workspace.source_file("example/A.java").unwrap_err();
        let _ = workspace
            .source_file_at(None, "example/A.java")
            .unwrap_err();
        let exact = workspace
            .source_file("source-a/example/A.java")
            .expect("exact report path");
        assert_eq!(exact.root_id, "custom-0");
        assert_eq!(exact.root_relative_path, "example/A.java");
        let rooted = workspace
            .source_file_at(Some("custom-1"), "example/A.java")
            .expect("root-qualified relative path");
        assert_eq!(rooted.report_path, "source-b/example/A.java");
        let _ = workspace.source_file("../example/A.java").unwrap_err();
    }

    #[test]
    fn java_analysis_workspace_discovers_new_catalog_roots_deterministically() {
        const SOURCE_SETS: &[JavaSourceSetDeclaration] = &[JavaSourceSetDeclaration {
            id: "main",
            visible_source_sets: &["main"],
        }];
        const SOURCE_ROOTS: &[JavaSourceRootDeclaration] = &[
            JavaSourceRootDeclaration {
                id: "declared-main",
                source_set: "main",
                minecraft_relative_path: "src/main/java",
                kind: CatalogJavaSourceRootKind::Declared,
                build_group: Some(JavaBuildSourceGroup::Main),
                honors_source_excludes: true,
            },
            JavaSourceRootDeclaration {
                id: "generated-example-main",
                source_set: "main",
                minecraft_relative_path: "build/generated/example/main",
                kind: CatalogJavaSourceRootKind::Generated,
                build_group: Some(JavaBuildSourceGroup::Main),
                honors_source_excludes: false,
            },
        ];
        const CATALOG: JavaSourceCatalog = JavaSourceCatalog {
            source_sets: SOURCE_SETS,
            roots: SOURCE_ROOTS,
        };

        let directory = tempfile::tempdir().expect("temporary catalog workspace");
        let worktree = directory.path();
        let minecraft_dir = worktree.join("platform/minecraft");
        let declared = minecraft_dir.join("src/main/java/example");
        let generated = minecraft_dir.join("build/generated/example/main/example");
        std::fs::create_dir_all(&declared).expect("declared root");
        std::fs::create_dir_all(&generated).expect("generated root");
        std::fs::write(declared.join("Z.java"), "package example; class Z {}")
            .expect("declared source");
        std::fs::write(declared.join("Skip.java"), "package example; class Skip {}")
            .expect("excluded source");
        std::fs::write(generated.join("A.java"), "package example; class A {}")
            .expect("generated source");

        let excludes = BTreeMap::from([("main".to_owned(), vec!["example/Skip.java".to_owned()])]);
        let mut roots = Vec::new();
        let mut root_authorities = Vec::new();
        let mut files = Vec::new();
        collect_catalog_roots(
            CATALOG,
            &minecraft_dir,
            worktree,
            &excludes,
            &mut roots,
            &mut root_authorities,
            &mut files,
        )
        .expect("catalog roots should be collected");
        deduplicate_files(&mut files).expect("catalog inventory should be deterministic");

        assert_eq!(
            roots
                .iter()
                .map(|root| root.id.as_str())
                .collect::<Vec<_>>(),
            ["declared-main", "generated-example-main"]
        );
        assert_eq!(
            files
                .iter()
                .map(|file| file.report_path.as_str())
                .collect::<Vec<_>>(),
            [
                "platform/minecraft/build/generated/example/main/example/A.java",
                "platform/minecraft/src/main/java/example/Z.java",
            ]
        );
        assert_eq!(
            declared_source_set_outputs(CATALOG)[0].visible_source_sets,
            ["main"]
        );
        assert_eq!(
            CATALOG
                .build_roots(JavaBuildSourceGroup::Main)
                .map(|root| root.id)
                .collect::<Vec<_>>(),
            ["declared-main", "generated-example-main"]
        );
    }

    #[test]
    fn java_analysis_workspace_inventory_covers_declared_source_sets() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary
            .path()
            .join("platform/minecraft/projections/fixture");
        write_workspace_catalog(
            temporary.path(),
            "fixture",
            "1.19.2",
            ProjectionEnvironment::Release,
            false,
        )
        .unwrap();
        write_named_workspace_fixture(&root, "1.19.2", "17").unwrap();
        for set in ["gametest", "datagen", "test"] {
            let directory = root.join(format!("src/{set}/java/example"));
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(
                directory.join("Example.java"),
                "package example; class Example {}\n",
            )
            .unwrap();
        }
        let workspace = JavaSourceWorkspace::resolve_generated_project_with_cache(
            &Default::default(),
            &root,
            &temporary.path().join("jdk-cache"),
            &temporary.path().join("source-cache"),
            None,
        )
        .unwrap();
        assert_eq!(workspace.context.branch, "project:fixture");
        let sets = workspace
            .context
            .source_sets
            .iter()
            .map(|source_set| source_set.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            sets,
            [
                "datagen",
                "gametest",
                "generated",
                "jdk:java-17",
                "main",
                "test"
            ]
        );
        for expected in ["main", "gametest", "datagen", "test"] {
            assert!(
                workspace
                    .files
                    .iter()
                    .any(|file| file.source_set == expected),
                "expected at least one {expected} Java source"
            );
        }
        assert!(workspace.classpath_entries.is_empty());
        assert!(
            workspace
                .context
                .source_roots
                .iter()
                .any(|root| root.id == "generated-antlr-main")
        );
        assert!(workspace.context.source_roots.iter().any(|root| {
            root.kind == JavaSourceRootKind::Jdk && root.source_set == "jdk:java-17" && !root.exists
        }));
        assert!(
            workspace
                .files
                .windows(2)
                .all(|pair| pair[0].report_path <= pair[1].report_path)
        );
    }
    #[test]
    fn branch_analysis_refuses_catalog_worktree_even_with_a_flat_source_tree() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let catalog = directory.path().join(CATALOG_PATH);
        std::fs::create_dir_all(catalog.parent().unwrap())?;
        std::fs::create_dir_all(directory.path().join("platform/minecraft/src/main/java"))?;
        ensure_legacy_analysis_worktree(directory.path())?;
        std::fs::write(catalog, "malformed catalog still marks current ownership")?;
        let error = ensure_legacy_analysis_worktree(directory.path()).unwrap_err();
        assert!(error.to_string().contains("--project-root"));
        Ok(())
    }
}
