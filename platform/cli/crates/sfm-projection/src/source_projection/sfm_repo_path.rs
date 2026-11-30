use super::checked_path::checked_directory;
use super::checked_path::checked_file;
use super::projection_definitions::CATALOG_PATH;
use super::projection_definitions::ProjectionDefinitions;
use super::projections_document::ProjectionCatalogV1;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use gix::discover as discover_repository;
use sfm_core::paths::AppHome;
use sfm_core::repo_root::configured_repo_root;
use std::fs;
use std::io::Read as _;
use std::ops::Deref;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;

pub const MAX_CATALOG_INPUT_BYTES: u64 = 1024 * 1024;

/// Canonical path to the checkout selected for an SFM operation.
///
/// The path is checked independently of the checkout's metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SfmRepoPath(PathBuf);

impl SfmRepoPath {
    /// Resolve the exact projection key of an existing generated project.
    ///
    /// # Errors
    /// Fails when the project path cannot be matched to a catalog projection.
    pub fn for_projection(project_root: &Path) -> Result<(Self, String)> {
        let (repo, project_root) = Self::containing_projections_file(project_root)?;
        let key = repo
            .read_projections()?
            .key_for_project(&repo, &project_root)?
            .to_owned();
        Ok((repo, key))
    }

    pub(super) fn containing_projections_file(project_root: &Path) -> Result<(Self, PathBuf)> {
        let project_root = checked_directory(project_root)?;
        let ancestor = project_root
            .ancestors()
            .find(|ancestor| ancestor.join(CATALOG_PATH).is_file())
            .ok_or_else(|| eyre!("project has no containing checkout projections catalog"))?;
        let repo = Self::try_from(ancestor)?;
        Ok((repo, project_root))
    }

    /// Read projection names and layout from the checkout's projections file.
    ///
    /// # Errors
    /// Fails when the projection catalog cannot be loaded.
    pub fn read_projections(&self) -> Result<ProjectionDefinitions> {
        let bytes = self.read_metadata(CATALOG_PATH, MAX_CATALOG_INPUT_BYTES)?;
        let text = from_utf8(&bytes).wrap_err("projections catalog is not UTF-8")?;
        let (document, _) = ProjectionCatalogV1::parse(text)?;
        Ok(document.projections)
    }

    /// Resolve an explicit path or discover the enclosing SFM Git worktree.
    ///
    /// # Errors
    /// Rejects a missing worktree or an unsafe or inaccessible directory.
    pub fn discover(repo_root: Option<&Path>, invocation_dir: &Path) -> Result<Self> {
        Self::discover_with_default(repo_root, invocation_dir, None)
    }

    /// Resolve an explicit path, discover the enclosing SFM Git worktree, or fall
    /// back to the configured default repo root persisted in [`AppHome`].
    ///
    /// Precedence when `repo_root` is omitted:
    /// 1. Containing Git worktree of `invocation_dir`, if it contains `platform/minecraft/projections.json`.
    /// 2. Persisted default repo root in `app_home` (`sfm repo-root set <path>`).
    ///
    /// # Errors
    /// Fails when neither the containing checkout nor a configured default provides
    /// a valid SFM repository root.
    pub fn discover_for_app_home(
        repo_root: Option<&Path>,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> Result<Self> {
        if let Some(root) = repo_root {
            return Self::resolve(root, invocation_dir);
        }
        ensure!(
            invocation_dir.is_absolute(),
            "SFM checkout discovery requires an absolute invocation directory"
        );
        let mut non_sfm_git_root = None;
        if let Ok(repository) = discover_repository(invocation_dir)
            && let Some(workdir) = repository.workdir()
        {
            if workdir.join(CATALOG_PATH).is_file() {
                return Self::resolve(workdir, invocation_dir);
            }
            non_sfm_git_root = Some(workdir.to_path_buf());
        }
        let configured = configured_repo_root(app_home)?;
        Self::resolve_discovered_fallback(
            non_sfm_git_root.as_deref(),
            configured.as_deref(),
            invocation_dir,
        )
    }

    fn discover_with_default(
        repo_root: Option<&Path>,
        invocation_dir: &Path,
        configured_default: Option<&Path>,
    ) -> Result<Self> {
        if let Some(root) = repo_root {
            return Self::resolve(root, invocation_dir);
        }
        ensure!(
            invocation_dir.is_absolute(),
            "SFM checkout discovery requires an absolute invocation directory"
        );
        let mut non_sfm_git_root = None;
        if let Ok(repository) = discover_repository(invocation_dir)
            && let Some(workdir) = repository.workdir()
        {
            if workdir.join(CATALOG_PATH).is_file() {
                return Self::resolve(workdir, invocation_dir);
            }
            non_sfm_git_root = Some(workdir.to_path_buf());
        }
        Self::resolve_discovered_fallback(
            non_sfm_git_root.as_deref(),
            configured_default,
            invocation_dir,
        )
    }

    fn resolve_discovered_fallback(
        non_sfm_git_root: Option<&Path>,
        configured_default: Option<&Path>,
        invocation_dir: &Path,
    ) -> Result<Self> {
        if let Some(configured) = configured_default {
            let resolved = Self::resolve(configured, invocation_dir)?;
            ensure!(
                resolved.as_path().join(CATALOG_PATH).is_file(),
                "configured repo root '{}' does not contain '{CATALOG_PATH}'; update it with `sfm repo-root set <path>` or pass `--repo-root <path>`",
                configured.display()
            );
            tracing::debug!(
                repo_root = %resolved.display(),
                "Using configured default repo root"
            );
            return Ok(resolved);
        }
        if let Some(other_git_root) = non_sfm_git_root {
            eyre::bail!(
                "current Git repository '{}' is not an SFM checkout (missing '{CATALOG_PATH}') and no default repo root is configured; run `sfm repo-root set <path>` or pass `--repo-root <path>`",
                other_git_root.display()
            );
        }
        eyre::bail!(
            "not inside an SFM Git checkout and no default repo root is configured; run `sfm repo-root set <path>` or pass `--repo-root <path>`"
        );
    }

    /// Resolve a relative checkout argument from the explicit invocation directory.
    ///
    /// # Errors
    /// Rejects a missing, unsafe or inaccessible checkout path.
    pub fn resolve(repo_root: &Path, invocation_dir: &Path) -> Result<Self> {
        let candidate = if repo_root == Path::new(".") {
            invocation_dir.to_path_buf()
        } else if repo_root.is_absolute() {
            repo_root.to_path_buf()
        } else {
            invocation_dir.join(repo_root)
        };
        Self::try_from(candidate.as_path())
    }

    #[must_use]
    pub fn as_path(&self) -> &Path {
        self.0.as_path()
    }

    /// Read one bounded metadata file relative to this checked checkout.
    ///
    /// # Errors
    /// Rejects unsafe paths, missing files, I/O failures and oversized inputs.
    pub fn read_metadata(&self, relative: &str, limit: u64) -> Result<Vec<u8>> {
        read_bounded_input(self.as_path(), relative, limit)
    }
}

impl TryFrom<&Path> for SfmRepoPath {
    type Error = eyre::Report;

    fn try_from(path: &Path) -> Result<Self> {
        checked_directory(path)
            .map(Self)
            .wrap_err("invalid source repository root")
    }
}

impl AsRef<Path> for SfmRepoPath {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl Deref for SfmRepoPath {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        self.as_path()
    }
}

impl From<SfmRepoPath> for PathBuf {
    fn from(path: SfmRepoPath) -> Self {
        path.0
    }
}

///
/// # Errors
/// Rejects unsafe paths and oversized files, and propagates read errors.
pub fn read_bounded_input(root: &Path, relative: &str, limit: u64) -> Result<Vec<u8>> {
    let path = checked_file(root, relative)?;
    let file =
        fs::File::open(&path).wrap_err_with(|| format!("cannot open source input `{relative}`"))?;
    ensure!(
        file.metadata()?.len() <= limit,
        "source input `{relative}` exceeds the {limit}-byte limit"
    );
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .wrap_err_with(|| format!("cannot read source input `{relative}`"))?;
    ensure!(
        bytes.len() as u64 <= limit,
        "source input `{relative}` exceeds the {limit}-byte limit"
    );
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_projection::core_catalog::write_project_catalog_fixture;
    use sfm_core::repo_root::REPO_ROOT_FILE;

    #[test]
    fn discover_for_app_home_uses_containing_sfm_checkout_before_configured_default() -> Result<()>
    {
        let root = tempfile::tempdir()?;
        let current = root.path().join("current-sfm");
        let configured = root.path().join("configured-sfm");
        gix::init(&current)?;
        gix::init(&configured)?;
        let nested = write_project_catalog_fixture(&current, "sfm-dev/mc-1.21.1", "1.21.1")?;
        write_project_catalog_fixture(&configured, "sfm-dev/mc-1.21.1", "1.21.1")?;

        let app_home = AppHome(root.path().join("app-home"));
        app_home.ensure_dir()?;
        fs::write(
            app_home.file_path(REPO_ROOT_FILE),
            dunce::canonicalize(&configured)?.display().to_string(),
        )?;

        let resolved = SfmRepoPath::discover_for_app_home(None, &nested, &app_home)?;
        assert_eq!(resolved, SfmRepoPath::try_from(current.as_path())?);
        Ok(())
    }

    #[test]
    fn discover_for_app_home_falls_back_from_unrelated_git_repo_and_plain_dir() -> Result<()> {
        let root = tempfile::tempdir()?;
        let unrelated_git = root.path().join("kriegsspiel");
        let plain_dir = root.path().join("outside");
        let configured = root.path().join("configured-sfm");
        gix::init(&unrelated_git)?;
        fs::create_dir(&plain_dir)?;
        write_project_catalog_fixture(&configured, "sfm-dev/mc-1.21.1", "1.21.1")?;

        let app_home = AppHome(root.path().join("app-home"));
        app_home.ensure_dir()?;
        fs::write(
            app_home.file_path(REPO_ROOT_FILE),
            dunce::canonicalize(&configured)?.display().to_string(),
        )?;

        let expected = SfmRepoPath::try_from(configured.as_path())?;
        assert_eq!(
            SfmRepoPath::discover_for_app_home(None, &unrelated_git, &app_home)?,
            expected
        );
        assert_eq!(
            SfmRepoPath::discover_for_app_home(None, &plain_dir, &app_home)?,
            expected
        );
        Ok(())
    }

    #[test]
    fn discover_for_app_home_reports_actionable_errors_when_unconfigured_or_invalid() -> Result<()>
    {
        let root = tempfile::tempdir()?;
        let unrelated_git = root.path().join("kriegsspiel");
        let invalid_configured = root.path().join("legacy-no-catalog");
        gix::init(&unrelated_git)?;
        fs::create_dir(&invalid_configured)?;

        let empty_home = AppHome(root.path().join("empty-home"));
        let err = SfmRepoPath::discover_for_app_home(None, &unrelated_git, &empty_home)
            .expect_err("unrelated repo without configured default should fail");
        assert!(
            err.to_string().contains("sfm repo-root set"),
            "unexpected error: {err:#}"
        );

        let configured_home = AppHome(root.path().join("configured-home"));
        configured_home.ensure_dir()?;
        fs::write(
            configured_home.file_path(REPO_ROOT_FILE),
            dunce::canonicalize(&invalid_configured)?
                .display()
                .to_string(),
        )?;
        let err = SfmRepoPath::discover_for_app_home(None, &unrelated_git, &configured_home)
            .expect_err("configured repo without catalog should fail");
        assert!(
            err.to_string().contains("does not contain")
                && err.to_string().contains("sfm repo-root set"),
            "unexpected error: {err:#}"
        );
        Ok(())
    }
}
