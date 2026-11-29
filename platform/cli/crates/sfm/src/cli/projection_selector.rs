use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::core_catalog::CoreCatalog;
use eyre::Result;
use eyre::WrapErr as _;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn resolve_projection_root(
    projection: &str,
    repo_root: Option<&Path>,
    invocation_dir: &Path,
) -> Result<PathBuf> {
    let catalog = CoreCatalog::load_for_invocation(repo_root, invocation_dir)?;
    let project_dir = catalog.catalog.project_dir(projection)?;
    checked_directory(&catalog.repo_root.join(project_dir))
        .wrap_err_with(|| format!("cannot resolve project root for projection `{projection}`"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_projection::core_catalog::write_project_catalog_fixture;
    use std::fs;

    #[test]
    fn resolves_exact_projection_from_containing_worktree() -> Result<()> {
        let checkout = tempfile::tempdir()?;
        let _ = gix::init(checkout.path())?;
        let project =
            write_project_catalog_fixture(checkout.path(), "sfm-dev/mc-1.21.1", "1.21.1")?;

        assert_eq!(
            resolve_projection_root("sfm-dev/mc-1.21.1", None, &project)?,
            fs::canonicalize(&project)?
        );
        assert!(resolve_projection_root("sfm-dev/mc-1.21.*", None, &project).is_err());
        assert!(resolve_projection_root("sfm-4.35.0/mc-1.21.1", None, &project).is_err());
        Ok(())
    }

    #[test]
    fn resolves_repo_root_relative_to_invocation_dir() -> Result<()> {
        let invocation = tempfile::tempdir()?;
        let checkout = invocation.path().join("checkout");
        let project = write_project_catalog_fixture(&checkout, "sfm-dev/mc-1.21.1", "1.21.1")?;

        assert_eq!(
            resolve_projection_root(
                "sfm-dev/mc-1.21.1",
                Some(Path::new("checkout")),
                invocation.path(),
            )?,
            fs::canonicalize(project)?
        );
        Ok(())
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn projection_source_inspection_works_without_a_configured_legacy_checkout() -> Result<()> {
        use crate::cancellation::CancellationToken;
        use crate::cli::Cli;
        use crate::cli::InvocationHomes;
        use crate::paths::AppHome;
        use crate::paths::CacheHome;

        let invocation = tempfile::tempdir()?;
        let checkout = invocation.path().join("checkout");
        let key = "sfm-dev/mc-1.19.2";
        let project = write_project_catalog_fixture(&checkout, key, "1.19.2")?;
        fs::write(
            project.join("sfm-toolchain.lock.json"),
            include_str!("../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"),
        )?;
        let cache = invocation.path().join("cache");
        let homes = InvocationHomes::new(
            AppHome(invocation.path().join("unconfigured-app-home")),
            Ok(CacheHome(cache.clone())),
        );
        for [group, operation] in [
            ["provider", "list"],
            ["cache", "audit"],
            ["cache", "cleanup"],
        ] {
            let cli = figue::from_slice::<Cli>(&[
                "dependency",
                "source",
                group,
                operation,
                "--projection",
                key,
                "--repo-root",
                "checkout",
            ])
            .into_result()?
            .get_silent();
            cli.invoke_in(CancellationToken::new(), invocation.path(), &homes)?;
        }
        assert!(cache.is_dir());
        Ok(())
    }
}
