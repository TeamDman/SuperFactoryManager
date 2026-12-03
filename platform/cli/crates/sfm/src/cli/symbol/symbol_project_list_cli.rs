use super::resolve_invocation_path;
use crate::cli::output::CliOutput;
use crate::cli::projection_selector::resolve_projection_root;
use facet::Facet;
use figue::{self as args};
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jar_build::engine::select_project_source_cache_with_home;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_java_analysis::java_analysis::JavaSourceWorkspace;
use sfm_java_analysis::java_analysis::JavaSymbolGlob;
use sfm_java_analysis::java_analysis::JavaSymbolIndex;
use sfm_java_analysis::java_analysis::SymbolListOutput;
use sfm_java_analysis::java_analysis::scan_generated_dependency_type;
use std::path::Path;
use std::path::PathBuf;

/// List declarations in a generated source projection without a branch index.
#[derive(Facet, Debug)]
pub struct SymbolProjectListArgs {
    /// Optional case-sensitive glob over canonical symbol selectors (`*` and `?`).
    #[facet(default, args::positional)]
    pub pattern: Option<String>,
    /// Generated standalone Gradle project root.
    #[facet(default, args::named)]
    pub project_root: Option<PathBuf>,
    /// Catalog key for a generated projection. Choose this or --project-root.
    #[facet(default, args::named)]
    pub projection: Option<String>,
    /// SFM checkout containing the projection catalog. Defaults to the current checkout.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Explicit exact-major JDK home, matching source build/run --java-home.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
}

impl SymbolProjectListArgs {
    /// # Errors
    ///
    /// Returns an error when the generated root or Java source cannot be read.
    pub fn invoke_in(
        self,
        host: &MinecraftToolchainEnvironment,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: Option<&CacheHome>,
    ) -> eyre::Result<CliOutput> {
        self.invoke_in_with_resolver(
            cancellation_token,
            invocation_dir,
            app_home,
            cache_home,
            |root, home| {
                let selected = select_project_source_cache_with_home(
                    root,
                    None,
                    cache_home,
                    cancellation_token,
                )?;
                JavaSourceWorkspace::resolve_generated_project_with_cache(
                    host,
                    root,
                    &selected.home().join("minecraft-toolchain/jbrsdk"),
                    &selected.home().0,
                    home,
                )
            },
        )
    }

    fn invoke_in_with_resolver(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: Option<&CacheHome>,
        resolve_workspace: impl FnOnce(&Path, Option<&Path>) -> eyre::Result<JavaSourceWorkspace>,
    ) -> eyre::Result<CliOutput> {
        cancellation_token.bail_if_cancelled()?;
        if self.repo_root.is_some() && self.projection.is_none() {
            eyre::bail!("--repo-root requires --projection");
        }
        let project_root = match (self.project_root, self.projection) {
            (Some(root), None) => {
                eyre::ensure!(
                    !root.as_os_str().is_empty(),
                    "--project-root cannot be empty"
                );
                resolve_invocation_path(root, invocation_dir)
            }
            (None, Some(projection)) => resolve_projection_root(
                &projection,
                self.repo_root.as_deref(),
                invocation_dir,
                app_home,
            )?,
            _ => {
                eyre::bail!("provide exactly one of --project-root or --projection");
            }
        };
        let java_home = self
            .java_home
            .map(|home| resolve_invocation_path(home, invocation_dir));
        let workspace = resolve_workspace(&project_root, java_home.as_deref())?;
        cancellation_token.bail_if_cancelled()?;
        let mut index = JavaSymbolIndex::build_definitions(&workspace)?;
        cancellation_token.bail_if_cancelled()?;
        let mut report = index.list(&JavaSymbolGlob::new(self.pattern));
        let mut dependency_incomplete = false;
        let exact_type = (!report.pattern.contains(['*', '?', ' '])
            && report.pattern.contains('.'))
        .then(|| report.pattern.clone());
        if report.definitions.is_empty()
            && let Some(qualified_name) = exact_type
        {
            let selected = select_project_source_cache_with_home(
                &project_root,
                None,
                cache_home,
                cancellation_token,
            )?;
            let scanned = scan_generated_dependency_type(
                &project_root,
                &selected.home().0,
                &qualified_name,
                cancellation_token,
            )?;
            dependency_incomplete = !scanned.complete;
            if !scanned.body.definitions.is_empty() {
                index = JavaSymbolIndex::build_with_dependencies(&workspace, &scanned.body, false)?;
                report = index.list(&JavaSymbolGlob::new(Some(qualified_name)));
            }
            report.diagnostics.extend(scanned.body.diagnostics);
        }
        // A missing project-selected JDK has no source span, so ordinary
        // symbol-list filtering would hide the reason external types are absent.
        report.diagnostics.extend(
            workspace
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == "java.jdk-source-unavailable")
                .cloned(),
        );
        report.diagnostics.sort();
        report.diagnostics.dedup();
        let exit_code = if dependency_incomplete {
            5
        } else {
            report.status()
        };
        Ok(CliOutput::facet_with_csv_and_status(
            report,
            SymbolListOutput::to_csv,
            exit_code,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::output::OutputFormat;
    use sfm_build::jdk::host_jbrsdk_platform;
    use sfm_lockfile::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use sha2::Digest as _;
    use sha2::Sha512;
    use std::fs;

    #[test]
    fn project_list_reports_missing_pinned_jdk_without_losing_project_symbols() {
        let temporary = tempfile::tempdir().expect("temporary generated project");
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/1.19.2");
        let main_root = project_root.join("src/main/java/example");
        let toolchain_root = project_root.join("gradle");
        fs::create_dir_all(&main_root).expect("main source root");
        fs::create_dir_all(&toolchain_root).expect("toolchain root");
        fs::write(
            project_root.join("settings.gradle"),
            "rootProject.name = 'sfm'\n",
        )
        .expect("settings.gradle");
        write_project_catalog_fixture(temporary.path(), "1.19.2", "1.19.2").unwrap();
        fs::write(
            toolchain_root.join("java-toolchain.gradle"),
            "JavaLanguageVersion.of(17)\n",
        )
        .expect("Java release");
        fs::write(
            main_root.join("Example.java"),
            "package example; public class Example { String name; }",
        )
        .expect("project source");
        write_offline_jdk_fixture_lock(&project_root, temporary.path());
        let app_home = AppHome(temporary.path().join("unused-app-home"));
        let output = SymbolProjectListArgs {
            pattern: Some("example.Example".to_owned()),
            project_root: Some(project_root.clone()),
            projection: None,
            repo_root: None,
            java_home: None,
        }
        .invoke_in_with_resolver(
            &CancellationToken::new(),
            temporary.path(),
            &app_home,
            None,
            |root, java_home| {
                assert!(java_home.is_none());
                JavaSourceWorkspace::resolve_generated_project_with_cache(
                    &MinecraftToolchainEnvironment::default(),
                    root,
                    &temporary.path().join("jdk-cache"),
                    &temporary.path().join("source-cache"),
                    None,
                )
            },
        )
        .expect("project symbol list");
        assert_eq!(output.exit_code(), 0);
        let json = output
            .render(Some(OutputFormat::Json), false)
            .expect("JSON report")
            .expect("typed report");
        assert!(json.contains("example.Example"));
        assert!(json.contains("java.jdk-source-unavailable"));
        assert!(json.contains("offline mode forbids downloading"));

        let missing_home = temporary.path().join("missing-explicit-jdk");
        let error = SymbolProjectListArgs {
            pattern: Some("example.Example".to_owned()),
            project_root: Some(project_root),
            projection: None,
            repo_root: None,
            java_home: Some(missing_home),
        }
        .invoke_in_with_resolver(
            &CancellationToken::new(),
            temporary.path(),
            &app_home,
            None,
            |root, java_home| {
                JavaSourceWorkspace::resolve_generated_project_with_cache(
                    &MinecraftToolchainEnvironment::default(),
                    root,
                    &temporary.path().join("jdk-cache"),
                    &temporary.path().join("source-cache"),
                    java_home,
                )
            },
        )
        .expect_err("explicit JDK home failure is an error");
        assert!(
            format!("{error:#}")
                .contains("explicit generated-project --java-home could not be used")
        );
    }

    fn write_offline_jdk_fixture_lock(project_root: &Path, fixture_root: &Path) {
        let mut lockfile: ArtifactLockfileV4 = facet_json::from_str(include_str!(
            "../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json"
        ))
        .expect("checked-in v4 lockfile");
        let pin = &mut lockfile.jdk_pins.as_mut().expect("JDK pin catalog")[0];
        let artifact = &mut pin.artifacts[0];
        let platform = host_jbrsdk_platform().expect("supported test platform");
        artifact.platform = platform.to_owned();
        artifact.url = format!(
            "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-{}-{platform}-{}.zip",
            pin.version, pin.build
        );
        artifact.sha512 = format!(
            "{:x}",
            Sha512::digest(fixture_root.to_string_lossy().as_bytes())
        );
        fs::write(
            project_root.join("sfm-toolchain.lock.json"),
            lockfile.to_canonical_json().expect("pinned lockfile JSON"),
        )
        .expect("project lockfile");
    }

    #[test]
    fn project_list_resolves_relative_java_home_from_invocation_directory() {
        let temporary = tempfile::tempdir().expect("invocation directory");
        let app_home = AppHome(temporary.path().join("unused-app-home"));
        let error = SymbolProjectListArgs {
            pattern: None,
            project_root: Some(PathBuf::from("platform/minecraft/projections/1.19.2")),
            projection: None,
            repo_root: None,
            java_home: Some(PathBuf::from("selected-jdk")),
        }
        .invoke_in_with_resolver(
            &CancellationToken::new(),
            temporary.path(),
            &app_home,
            None,
            |root, java_home| {
                assert_eq!(
                    root,
                    temporary
                        .path()
                        .join("platform/minecraft/projections/1.19.2")
                );
                assert_eq!(
                    java_home,
                    Some(temporary.path().join("selected-jdk").as_path())
                );
                eyre::bail!("verified CLI paths");
            },
        )
        .expect_err("test resolver stops after checking paths");
        assert!(error.to_string().contains("verified CLI paths"));
    }

    #[test]
    fn project_list_resolves_named_projection_and_relative_java_home() -> eyre::Result<()> {
        let invocation = tempfile::tempdir()?;
        let app_home = AppHome(invocation.path().join("unused-app-home"));
        let projection = "sfm-4.35.0/mc-1.19.2";
        let project_root = write_project_catalog_fixture(
            &invocation.path().join("checkout"),
            projection,
            "1.19.2",
        )?;
        let expected_root = fs::canonicalize(project_root)?;
        let parsed = figue::from_slice::<SymbolProjectListArgs>(&[
            "example.Example",
            "--projection",
            projection,
            "--repo-root",
            "checkout",
            "--java-home",
            "selected-jdk",
        ])
        .into_result()?
        .get_silent();
        let error = parsed
            .invoke_in_with_resolver(
                &CancellationToken::new(),
                invocation.path(),
                &app_home,
                None,
                |root, java_home| {
                    assert_eq!(root, expected_root);
                    assert_eq!(
                        java_home,
                        Some(invocation.path().join("selected-jdk").as_path())
                    );
                    eyre::bail!("verified CLI paths");
                },
            )
            .expect_err("test resolver stops after checking paths");
        assert_eq!(error.to_string(), "verified CLI paths");
        Ok(())
    }

    #[test]
    fn project_list_requires_one_workspace_selector() -> eyre::Result<()> {
        let invocation = tempfile::tempdir()?;
        let app_home = AppHome(invocation.path().join("unused-app-home"));
        let ambiguous_message = "provide exactly one of --project-root or --projection";
        for (arguments, expected) in [
            ([].as_slice(), ambiguous_message),
            (
                ["--project-root", "root", "--projection", "example"].as_slice(),
                ambiguous_message,
            ),
            (
                ["--repo-root", "checkout", "--project-root", "root"].as_slice(),
                "--repo-root requires --projection",
            ),
        ] {
            let parsed = figue::from_slice::<SymbolProjectListArgs>(arguments)
                .into_result()?
                .get_silent();
            let error = parsed
                .invoke_in_with_resolver(
                    &CancellationToken::new(),
                    invocation.path(),
                    &app_home,
                    None,
                    |_, _| panic!("workspace selector should be rejected before resolution"),
                )
                .unwrap_err();
            assert_eq!(error.to_string(), expected);
        }
        Ok(())
    }
}
