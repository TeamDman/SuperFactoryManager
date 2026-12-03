use super::super::JavaClasspathMode;
use super::super::JavaSourceExclusionOutput;
use super::super::JavaSourceRootOutput;
use super::super::JdkSourceDomainState;
use super::super::read_version_source_excludes;
use super::analysis_context::context;
use super::analysis_context::fingerprint;
use super::catalog_roots::collect_catalog_roots_with_resolver;
use super::catalog_roots::declared_source_set_outputs;
use super::custom_workspace::collect_custom_workspace;
use super::java_release::read_java_release;
use super::java_source_file::JavaSourceFile;
use super::java_source_root_authority::JavaSourceRootAuthority;
use super::java_source_workspace::JavaSourceWorkspace;
use super::source_inventory::deduplicate_files;
use super::source_paths::normalize_slashes;
use crate::branch_targets::select_single_worktree_target;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::java_source_catalog::JAVA_SOURCE_CATALOG;
use crate::java_source_catalog::JavaSourceCatalog;
use crate::paths::AppHome;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::toolchain_lockfile_schema::read_current;
use crate::toolchain_lockfile_schema::read_profile_source_excludes;
use eyre::Context as _;
use sfm_build::branch_selector::BranchSelector;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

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
}

/// Branch selection is reserved for historical worktrees. Current catalog
/// checkouts require an exact generated projection, never the adjacent flat tree.
pub(super) fn ensure_legacy_analysis_worktree(worktree: &Path) -> eyre::Result<()> {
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

pub(super) fn collect_catalog_roots(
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

pub(super) fn normalize_source_set_id(value: &str) -> eyre::Result<String> {
    let value = value.strip_suffix("-java").unwrap_or(value);
    if JAVA_SOURCE_CATALOG.source_set(value).is_some() {
        Ok(value.to_owned())
    } else {
        eyre::bail!("lockfile feature references unknown Java source set `{value}`");
    }
}
