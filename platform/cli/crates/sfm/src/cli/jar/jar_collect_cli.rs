use crate::cli::jar::get_jar_dir;
use crate::cli::resolved_catalog_projection::ResolvedCatalogProjection;
use eyre::Context;
use eyre::bail;
use facet::Facet;
use figue as args;
use sfm_core::paths::AppHome;
use sfm_core::worktree::get_sorted_worktrees;
use std::fs::copy;
use std::fs::create_dir_all;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use tracing::info;
use tracing::warn;

/// Arguments for collecting release jars into the configured jar directory.
#[derive(Facet, Debug)]
pub struct JarCollectArgs {
    /// Projection key or glob from `projections.json` (for example `sfm-4.35.0/*`).
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing `projections.json`; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Specific `.jar` filename inside each matched projection's `build/libs` directory.
    #[facet(default, args::named)]
    pub jar_name: Option<String>,
}

impl JarCollectArgs {
    /// # Errors
    ///
    /// Returns an error if the jar directory, projection catalog, or jar artifacts cannot be read or updated.
    pub fn invoke(self, invocation_dir: &Path, app_home: &AppHome) -> eyre::Result<()> {
        if let Some(selector) = self.projection {
            return collect_projection_jars(
                &selector,
                self.repo_root.as_deref(),
                self.jar_name.as_deref(),
                invocation_dir,
                app_home,
            );
        }

        if self.repo_root.is_some() {
            bail!("--repo-root requires --projection.");
        }
        if self.jar_name.is_some() {
            bail!("--jar-name requires --projection.");
        }

        collect_legacy_worktree_jars(app_home)
    }
}

fn collect_projection_jars(
    selector: &str,
    repo_root: Option<&Path>,
    jar_name: Option<&str>,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<()> {
    if let Some(name) = jar_name {
        validate_jar_file_name(name)?;
    }

    let projections =
        ResolvedCatalogProjection::resolve_glob(selector, repo_root, invocation_dir, app_home)?;
    ResolvedCatalogProjection::ensure_unique_minecraft_versions(selector, &projections)?;

    let jar_dir = get_jar_dir(app_home)?;
    create_dir_all(&jar_dir)?;

    let mut copied = 0usize;
    let mut skipped = 0usize;

    for projection in projections {
        let libs_dir = projection.project_root.join("build").join("libs");
        let (source_jar, dest_file_name) = if let Some(explicit_name) = jar_name {
            let candidate = libs_dir.join(explicit_name);
            if !candidate.is_file() {
                bail!(
                    "Missing jar `{explicit_name}` for projection `{}` at {}",
                    projection.key,
                    candidate.display()
                );
            }
            let mod_name = super::jar_shared::read_mod_name_or_default(
                &projection.project_root.join("gradle.properties"),
            );
            let canonical_name = format!(
                "{mod_name}-MC{}-{}.jar",
                projection.minecraft_version, projection.mod_version
            );
            (candidate, canonical_name)
        } else {
            if !libs_dir.exists() {
                warn!(
                    projection = %projection.key,
                    path = %libs_dir.display(),
                    "Skipping projection: missing build/libs"
                );
                skipped += 1;
                continue;
            }
            let Some(candidate) =
                super::jar_shared::pick_jar_for_mod_version(&libs_dir, &projection.mod_version)?
            else {
                warn!(
                    projection = %projection.key,
                    mod_version = %projection.mod_version,
                    path = %libs_dir.display(),
                    "Skipping projection: no matching jar for mod_version"
                );
                skipped += 1;
                continue;
            };
            let dest_name = super::jar_shared::release_jar_file_name(&candidate)?;
            (candidate, dest_name)
        };

        let destination = jar_dir.join(&dest_file_name);
        copy(&source_jar, &destination).wrap_err_with(|| {
            format!(
                "Failed to copy jar from {} to {}",
                source_jar.display(),
                destination.display()
            )
        })?;

        info!(
            projection = %projection.key,
            mc_version = %projection.minecraft_version,
            mod_version = %projection.mod_version,
            source = %source_jar.display(),
            dest = %destination.display(),
            "Collected jar"
        );
        copied += 1;
    }

    info!(
        "Collected {copied} jar(s) into {} (skipped {skipped}).",
        jar_dir.display()
    );
    Ok(())
}

fn validate_jar_file_name(name: &str) -> eyre::Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed != name {
        bail!(
            "--jar-name must be a non-empty .jar filename without leading or trailing whitespace: `{name}`"
        );
    }
    let path = Path::new(name);
    let mut components = path.components();
    let is_single_normal = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && !name.contains('/')
        && !name.contains('\\');
    if !is_single_normal
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jar"))
    {
        bail!("--jar-name must be a plain .jar filename inside build/libs: `{name}`");
    }
    Ok(())
}

fn collect_legacy_worktree_jars(app_home: &AppHome) -> eyre::Result<()> {
    let jar_dir = get_jar_dir(app_home)?;
    create_dir_all(&jar_dir)?;

    let worktrees = get_sorted_worktrees(app_home)?;

    if worktrees.is_empty() {
        info!("No worktrees found.");
        return Ok(());
    }

    let mut copied = 0usize;
    let mut skipped = 0usize;

    for wt in worktrees {
        let gradle_properties = wt
            .path
            .join("platform")
            .join("minecraft")
            .join("gradle.properties");
        let libs_dir = wt
            .path
            .join("platform")
            .join("minecraft")
            .join("build")
            .join("libs");

        if !gradle_properties.exists() {
            warn!(
                branch = %wt.branch,
                path = %gradle_properties.display(),
                "Skipping worktree: missing gradle.properties"
            );
            skipped += 1;
            continue;
        }

        if !libs_dir.exists() {
            warn!(
                branch = %wt.branch,
                path = %libs_dir.display(),
                "Skipping worktree: missing build/libs"
            );
            skipped += 1;
            continue;
        }

        let mod_version =
            super::jar_shared::read_mod_version(&gradle_properties).wrap_err_with(|| {
                format!(
                    "Failed to read mod_version for branch {} from {}",
                    wt.branch,
                    gradle_properties.display()
                )
            })?;

        let Some(jar) = super::jar_shared::pick_jar_for_mod_version(&libs_dir, &mod_version)?
        else {
            warn!(
                branch = %wt.branch,
                mod_version = %mod_version,
                path = %libs_dir.display(),
                "Skipping worktree: no matching jar for mod_version"
            );
            skipped += 1;
            continue;
        };

        let destination = jar_dir.join(super::jar_shared::release_jar_file_name(&jar)?);

        copy(&jar, &destination).wrap_err_with(|| {
            format!(
                "Failed to copy jar from {} to {}",
                jar.display(),
                destination.display()
            )
        })?;

        info!(
            branch = %wt.branch,
            mod_version = %mod_version,
            source = %jar.display(),
            dest = %destination.display(),
            "Collected jar"
        );
        copied += 1;
    }

    info!(
        "Collected {copied} jar(s) into {} (skipped {skipped}).",
        jar_dir.display()
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::JarCollectArgs;
    use super::validate_jar_file_name;
    use eyre::Result;
    use sfm_core::paths::AppHome;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::fs;
    use std::path::Path;

    fn configure_jar_dir(app_home: &AppHome, jar_dir: &Path) -> Result<()> {
        app_home.ensure_dir()?;
        fs::create_dir_all(jar_dir)?;
        fs::write(
            app_home.file_path("jar_dir.txt"),
            jar_dir.display().to_string(),
        )?;
        Ok(())
    }

    #[test]
    fn collects_projection_rust_jar_and_explicit_candidate_jar() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let repo = temp.path().join("repo");
        let project = write_project_catalog_fixture(&repo, "sfm-4.35.0/mc-1.21.0", "1.21")?;
        let projections_json = repo.join("platform/minecraft/projections.json");
        let updated_catalog = fs::read_to_string(&projections_json)?.replace("4.34.0", "4.35.0");
        fs::write(&projections_json, updated_catalog)?;

        let libs_dir = project.join("build/libs");
        fs::create_dir_all(&libs_dir)?;
        fs::write(
            project.join("gradle.properties"),
            "mod_name=Super Factory Manager (SFM)\nmod_version=4.35.0\n",
        )?;
        fs::write(
            libs_dir.join("Super Factory Manager (SFM)-MC1.21-4.35.0-rust.jar"),
            b"auto-picked-jar",
        )?;
        fs::write(
            libs_dir.join("sfm-4.35.0-release-20261209.jar"),
            b"candidate-release-jar",
        )?;

        let app_home = AppHome(temp.path().join("app-home"));
        let jar_dir = temp.path().join("jars");
        configure_jar_dir(&app_home, &jar_dir)?;

        JarCollectArgs {
            projection: Some("sfm-4.35.0/*".to_owned()),
            repo_root: Some(repo.clone()),
            jar_name: None,
        }
        .invoke(temp.path(), &app_home)?;

        let canonical_dest = jar_dir.join("Super Factory Manager (SFM)-MC1.21-4.35.0.jar");
        assert_eq!(fs::read(&canonical_dest)?, b"auto-picked-jar");

        JarCollectArgs {
            projection: Some("sfm-4.35.0/*".to_owned()),
            repo_root: Some(repo),
            jar_name: Some("sfm-4.35.0-release-20261209.jar".to_owned()),
        }
        .invoke(temp.path(), &app_home)?;

        assert_eq!(fs::read(&canonical_dest)?, b"candidate-release-jar");
        Ok(())
    }

    #[test]
    fn rejects_unsafe_jar_names_and_missing_explicit_jar() -> Result<()> {
        for bad in [
            "",
            "../escape.jar",
            "sub/file.jar",
            "not-a-jar.zip",
            " a.jar",
        ] {
            assert!(validate_jar_file_name(bad).is_err(), "{bad:?}");
        }
        validate_jar_file_name("sfm-4.35.0-release.jar")?;

        let temp = tempfile::tempdir()?;
        let repo = temp.path().join("repo");
        let _project = write_project_catalog_fixture(&repo, "sfm-4.35.0/mc-1.21.0", "1.21")?;
        let app_home = AppHome(temp.path().join("app-home"));
        configure_jar_dir(&app_home, &temp.path().join("jars"))?;

        let error = JarCollectArgs {
            projection: Some("sfm-4.35.0/*".to_owned()),
            repo_root: Some(repo),
            jar_name: Some("missing.jar".to_owned()),
        }
        .invoke(temp.path(), &app_home)
        .expect_err("missing explicit jar must fail");
        assert!(error.to_string().contains("missing.jar"));
        Ok(())
    }
}
