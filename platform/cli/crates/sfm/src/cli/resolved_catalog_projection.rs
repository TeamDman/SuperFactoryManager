use eyre::Result;
use eyre::WrapErr as _;
use eyre::bail;
use sfm_core::paths::AppHome;
use sfm_projection::checked_path::checked_directory;
use sfm_projection::core_catalog::CoreCatalog;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

/// One catalog projection resolved to its validated on-disk directory and metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ResolvedCatalogProjection {
    pub(crate) key: String,
    pub(crate) project_root: PathBuf,
    pub(crate) minecraft_version: String,
    pub(crate) mod_version: String,
}

impl ResolvedCatalogProjection {
    pub(crate) fn resolve_glob(
        selector: &str,
        repo_root: Option<&Path>,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> Result<Vec<Self>> {
        let catalog =
            CoreCatalog::load_for_invocation_with_app_home(repo_root, invocation_dir, app_home)?;
        let names = catalog.catalog.matching_glob_projections(selector)?;
        let mut resolved = Vec::with_capacity(names.len());
        for name in names {
            let key = name.as_str();
            let definition = catalog.catalog.entry(key)?;
            let relative_dir = catalog.catalog.project_dir(key)?;
            let project_root = checked_directory(&catalog.repo_root.join(relative_dir))
                .wrap_err_with(|| format!("cannot resolve project root for projection `{key}`"))?;
            resolved.push(Self {
                key: key.to_owned(),
                project_root,
                minecraft_version: definition.minecraft_version.clone(),
                mod_version: definition.mod_version.to_string(),
            });
        }
        Ok(resolved)
    }

    pub(crate) fn resolve_minecraft_versions(
        selector: &str,
        repo_root: Option<&Path>,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> Result<BTreeSet<String>> {
        let catalog =
            CoreCatalog::load_for_invocation_with_app_home(repo_root, invocation_dir, app_home)?;
        let names = catalog.catalog.matching_glob_projections(selector)?;
        let mut versions = BTreeSet::new();
        for name in names {
            let definition = catalog.catalog.entry(name.as_str())?;
            versions.insert(definition.minecraft_version.clone());
        }
        Ok(versions)
    }

    pub(crate) fn ensure_unique_minecraft_versions(
        selector: &str,
        projections: &[Self],
    ) -> Result<()> {
        let mut seen: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for projection in projections {
            seen.entry(projection.minecraft_version.as_str())
                .or_default()
                .push(projection.key.as_str());
        }
        for (mc_version, keys) in seen {
            if keys.len() > 1 {
                bail!(
                    "Projection selector `{selector}` matched multiple projections for Minecraft {mc_version}: {}; select a single projection family such as `sfm-4.35.0/*`",
                    keys.join(", ")
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::ResolvedCatalogProjection;
    use eyre::Result;
    use sfm_core::paths::AppHome;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn resolves_matching_projections_and_checks_unique_minecraft_versions() -> Result<()> {
        let invocation = tempfile::tempdir()?;
        let checkout = invocation.path().join("checkout");
        let project = write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.21.0", "1.21")?;
        let app_home = AppHome(invocation.path().join("app-home"));

        let resolved = ResolvedCatalogProjection::resolve_glob(
            "sfm-4.35.0/*",
            Some(PathBuf::from("checkout").as_path()),
            invocation.path(),
            &app_home,
        )?;
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].key, "sfm-4.35.0/mc-1.21.0");
        assert_eq!(resolved[0].project_root, fs::canonicalize(&project)?);
        assert_eq!(resolved[0].minecraft_version, "1.21");
        ResolvedCatalogProjection::ensure_unique_minecraft_versions("sfm-4.35.0/*", &resolved)?;

        let duplicate = vec![
            resolved[0].clone(),
            ResolvedCatalogProjection {
                key: "sfm-dev/mc-1.21.0".to_owned(),
                ..resolved[0].clone()
            },
        ];
        let error = ResolvedCatalogProjection::ensure_unique_minecraft_versions("*", &duplicate)
            .expect_err("duplicate Minecraft versions must be rejected");
        assert!(error.to_string().contains("Minecraft 1.21"));
        assert!(error.to_string().contains("sfm-4.35.0/mc-1.21.0"));
        assert!(error.to_string().contains("sfm-dev/mc-1.21.0"));
        Ok(())
    }
}
