use super::SymbolQueryWorkspaceArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_java_analysis::java_analysis::JavaSymbolGlob;
use sfm_java_analysis::java_analysis::SymbolListOutput;
use std::path::Path;

#[derive(Facet, Debug)]
pub struct SymbolListArgs {
    /// Optional case-sensitive glob over canonical symbol selectors (`*` and `?`).
    #[facet(default, args::positional)]
    pub pattern: Option<String>,
    #[facet(flatten)]
    pub workspace: SymbolQueryWorkspaceArgs,
}

impl SymbolListArgs {
    /// Run symbol enumeration against an explicit invocation directory.
    ///
    /// # Errors
    ///
    /// Returns an error when workspace resolution, parsing, or indexing fails.
    pub fn invoke_in(
        self,
        host: &MinecraftToolchainEnvironment,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: Option<&CacheHome>,
    ) -> eyre::Result<CliOutput> {
        let pattern = JavaSymbolGlob::new(self.pattern);
        let resolved = self
            .workspace
            .resolve(host, invocation_dir, app_home, cache_home)?;
        let project_diagnostics = super::project_jdk_diagnostics(&resolved);
        let result = super::build_query_index(
            host,
            &resolved,
            false,
            super::DependencySymbolQuery::List(&pattern),
            cancellation_token,
            app_home,
            false,
        )?;
        let mut report = result.index.list(&pattern);
        if let Some(dependency_index) = result.dependency_index {
            report = report.with_dependency_index(dependency_index);
        }
        super::append_project_jdk_diagnostics(&mut report.diagnostics, project_diagnostics);
        super::append_project_jdk_diagnostics(&mut report.diagnostics, result.project_diagnostics);
        let exit_code = if result.project_incomplete {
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
    use crate::cli::symbol::SymbolListUsagesArgs;
    use crate::cli::symbol::SymbolShowDefinitionArgs;
    use sfm_build::jar_build::engine::select_project_source_cache;
    use sfm_core::hash::ContentHash;
    use sfm_core::hash::ContentHashAlgorithm;
    use sfm_java_analysis::java_analysis::JavaAnalysisScenarioFixture;
    use sfm_java_analysis::java_analysis::with_java_analysis_scenario_fixture;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::fs;
    use std::io::Cursor;
    use std::io::Error as IoError;
    use std::io::ErrorKind;
    use std::io::Write as _;
    use std::path::PathBuf;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn generated_project_fixture() -> (tempfile::TempDir, SymbolQueryWorkspaceArgs) {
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
        .expect("Gradle settings");
        write_project_catalog_fixture(temporary.path(), "1.19.2", "1.19.2").unwrap();
        fs::write(
            toolchain_root.join("java-toolchain.gradle"),
            "JavaLanguageVersion.of(17)\n",
        )
        .expect("Java release");
        fs::write(
            main_root.join("Example.java"),
            "package example; public class Example { public int value; public int get() { return value; } }",
        )
        .expect("Java source");
        let workspace = SymbolQueryWorkspaceArgs {
            branch: None,
            project_root: Some(PathBuf::from("platform/minecraft/projections/1.19.2")),
            projection: None,
            repo_root: None,
            source_root: Vec::new(),
            classpath_mode: None,
            java_home: None,
            cache_root: None,
        };
        (temporary, workspace)
    }

    #[test]
    fn generated_project_queries_use_only_project_sources_and_no_dependency_index() {
        let app_home_directory = tempfile::tempdir().expect("isolated application home");
        let app_home = &AppHome(app_home_directory.path().to_path_buf());
        let (temporary, mut workspace) = generated_project_fixture();
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/1.19.2");
        workspace.project_root = None;
        workspace.projection = Some("1.19.2".to_owned());
        workspace.repo_root = Some(PathBuf::from("."));
        let resolved = workspace
            .clone()
            .resolve(
                &MinecraftToolchainEnvironment::default(),
                temporary.path(),
                app_home,
                None,
            )
            .unwrap();
        assert_eq!(resolved.workspace.context.branch, "project:1.19.2");
        assert!(resolved.generated_project);
        assert_eq!(resolved.workspace.classpath_entries.len(), 0);
        assert_eq!(
            resolved.project_root,
            Some(fs::canonicalize(&project_root).unwrap())
        );

        let list = SymbolListArgs {
            pattern: Some("example.Example".to_owned()),
            workspace: workspace.clone(),
        }
        .invoke_in(
            &MinecraftToolchainEnvironment::default(),
            &CancellationToken::new(),
            temporary.path(),
            app_home,
            None,
        )
        .expect("generated-project symbol list");
        assert_eq!(list.exit_code(), 0);
        let list_json = list
            .render(Some(OutputFormat::Json), false)
            .expect("JSON list report")
            .expect("typed list report");
        assert!(list_json.contains("example.Example"));
        assert!(list_json.contains("project:1.19.2"));
        assert!(list_json.contains("java.jdk-source-unavailable"));
        assert!(!list_json.contains("dependency_index"));

        let definition = SymbolShowDefinitionArgs {
            selector: vec!["example.Example".to_owned()],
            source_path: None,
            source_root_id: None,
            line: None,
            column: None,
            workspace: workspace.clone(),
        }
        .invoke_in(
            &MinecraftToolchainEnvironment::default(),
            &CancellationToken::new(),
            temporary.path(),
            app_home,
        )
        .expect("generated-project definition");
        assert_eq!(definition.exit_code(), 0);
        let definition_json = definition
            .render(Some(OutputFormat::Json), false)
            .expect("JSON definition report")
            .expect("typed definition report");
        assert!(definition_json.contains("example.Example"));
        assert!(definition_json.contains("java.jdk-source-unavailable"));
        assert!(!definition_json.contains("dependency_index"));

        let usages = SymbolListUsagesArgs {
            selector: vec!["example.Example".to_owned()],
            source_path: None,
            source_root_id: None,
            line: None,
            column: None,
            workspace,
        }
        .invoke_in(
            &MinecraftToolchainEnvironment::default(),
            &CancellationToken::new(),
            temporary.path(),
            app_home,
            None,
        )
        .expect("generated-project usages");
        let usage_json = usages
            .render(Some(OutputFormat::Json), false)
            .expect("JSON usage report")
            .expect("typed usage report");
        assert!(usage_json.contains("project:1.19.2"));
        assert!(usage_json.contains("java.jdk-source-unavailable"));
        assert!(!usage_json.contains("dependency_index"));
        assert!(!project_root.join(".gradle").exists());
        assert!(!project_root.join("build").exists());
    }

    #[test]
    fn generated_project_selector_queries_use_pinned_cached_classfiles() {
        let app_home_directory = tempfile::tempdir().expect("isolated application home");
        let app_home = &AppHome(app_home_directory.path().to_path_buf());
        let (temporary, workspace) = generated_project_fixture();
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/1.19.2");
        fs::write(
            project_root.join("src/main/java/example/Use.java"),
            "package example; import dep.External; public class Use { External value; }",
        )
        .unwrap();
        let cache_root = temporary.path().join("sfm-toolchain-data");
        drop(select_project_source_cache(&project_root, None, &CancellationToken::new()).unwrap());
        let jar_path = cache_root.join("minecraft-toolchain/maven/dep/library.jar");
        fs::create_dir_all(jar_path.parent().unwrap()).unwrap();
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file("dep/External.class", SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 61, 0, 1, 0, 1])
            .unwrap();
        let bytes = archive.finish().unwrap().into_inner();
        fs::write(&jar_path, &bytes).unwrap();
        let hash = ContentHash::from_bytes(&bytes, ContentHashAlgorithm::Blake3);
        fs::write(
            project_root.join("sfm-toolchain.lock.json"),
            format!(
                r#"{{"schema_version":4,"platform":{{"minecraft_dependency":"minecraft","loader_dependency":"loader"}},"policy":{{"allow_local_artifact_cache":false}},"repositories":[{{"id":"fixture","url":"https://repo.example/"}}],"features":[],"profiles":[{{"id":"gradle","features":[]}},{{"id":"rust-toolchain","features":[]}}],"dependencies":[{{"id":"minecraft","kind":"minecraft","role":"platform","components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"minecraft","requested_version":"1.19.2"}}}},"scopes":["compile"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"mc","expected_hash":"{hash}","cache_path":"$sfm-cache/minecraft/versions/1.19.2/version.json"}},"source_providers":[]}}]}},{{"id":"loader","kind":"loader","role":"platform","components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"loader","requested_version":"1"}}}},"scopes":["compile"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"dep-library","resolved_coordinate":"dep:library:1","expected_hash":"{hash}","cache_path":"$sfm-cache/maven/dep/library.jar"}},"source_providers":[]}}]}}],"artifacts":[{{"id":"mc","owner":{{"dependency_id":"minecraft","component_id":"main"}},"purposes":["build"],"hash":"{hash}","cache_path":"$sfm-cache/minecraft/versions/1.19.2/version.json","provenance":"remote-http"}},{{"id":"dep-library","owner":{{"dependency_id":"loader","component_id":"main"}},"purposes":["build"],"coordinate":"dep:library:1","hash":"{hash}","cache_path":"$sfm-cache/maven/dep/library.jar","provenance":"remote-maven"}}]}}"#
            ),
        )
        .unwrap();
        with_java_analysis_scenario_fixture(
            JavaAnalysisScenarioFixture {
                jdk_source_tree: temporary.path().join("unavailable-jdk"),
                cache_home: CacheHome(cache_root),
                decompiler_runtime_identity: "sfm:scenario_decompiler_runtime@1".to_owned(),
            },
            || {
                let definition = SymbolShowDefinitionArgs {
                    selector: vec!["dep.External".to_owned()],
                    source_path: None,
                    source_root_id: None,
                    line: None,
                    column: None,
                    workspace: workspace.clone(),
                }
                .invoke_in(
                    &MinecraftToolchainEnvironment::default(),
                    &CancellationToken::new(),
                    temporary.path(),
                    app_home,
                )
                .unwrap();
                let json = definition
                    .render(Some(OutputFormat::Json), false)
                    .unwrap()
                    .unwrap();
                assert_eq!(definition.exit_code(), 0, "{json}");
                assert!(json.contains("dep.External"));
                assert!(json.contains("External.class"));

                let usages = SymbolListUsagesArgs {
                    selector: vec!["dep.External".to_owned()],
                    source_path: None,
                    source_root_id: None,
                    line: None,
                    column: None,
                    workspace,
                }
                .invoke_in(
                    &MinecraftToolchainEnvironment::default(),
                    &CancellationToken::new(),
                    temporary.path(),
                    app_home,
                    None,
                )
                .unwrap();
                assert_eq!(usages.exit_code(), 0);
                let json = usages
                    .render(Some(OutputFormat::Json), false)
                    .unwrap()
                    .unwrap();
                assert!(json.contains("src/main/java/example/Use.java"));
                assert!(json.contains("dep.External"));
                assert!(!project_root.join(".gradle").exists());
            },
        );
    }

    #[test]
    fn generated_project_exact_member_selectors_use_pinned_cached_classfiles() {
        let app_home_directory = tempfile::tempdir().expect("isolated application home");
        let app_home = &AppHome(app_home_directory.path().to_path_buf());
        let (temporary, workspace) = generated_project_fixture();
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/1.19.2");
        let cache_root = temporary.path().join("sfm-toolchain-data");
        drop(select_project_source_cache(&project_root, None, &CancellationToken::new()).unwrap());
        let jar_path = cache_root.join("minecraft-toolchain/maven/dep/library.jar");
        fs::create_dir_all(jar_path.parent().unwrap()).unwrap();
        let jar = member_classfile_jar(&member_classfile());
        fs::write(&jar_path, &jar).unwrap();
        let pin = |jar: &[u8]| {
            let hash = ContentHash::from_bytes(jar, ContentHashAlgorithm::Blake3);
            fs::write(
                project_root.join("sfm-toolchain.lock.json"),
                format!(
                    r#"{{"schema_version":4,"platform":{{"minecraft_dependency":"minecraft","loader_dependency":"loader"}},"policy":{{"allow_local_artifact_cache":false}},"repositories":[{{"id":"fixture","url":"https://repo.example/"}}],"features":[],"profiles":[{{"id":"gradle","features":[]}},{{"id":"rust-toolchain","features":[]}}],"dependencies":[{{"id":"minecraft","kind":"minecraft","role":"platform","components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"minecraft","requested_version":"1.19.2"}}}},"scopes":["compile"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"mc","expected_hash":"{hash}","cache_path":"$sfm-cache/minecraft/versions/1.19.2/version.json"}},"source_providers":[]}}]}},{{"id":"loader","kind":"loader","role":"platform","components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"loader","requested_version":"1"}}}},"scopes":["compile"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"dep-library","resolved_coordinate":"dep:library:1","expected_hash":"{hash}","cache_path":"$sfm-cache/maven/dep/library.jar"}},"source_providers":[]}}]}}],"artifacts":[{{"id":"mc","owner":{{"dependency_id":"minecraft","component_id":"main"}},"purposes":["build"],"hash":"{hash}","cache_path":"$sfm-cache/minecraft/versions/1.19.2/version.json","provenance":"remote-http"}},{{"id":"dep-library","owner":{{"dependency_id":"loader","component_id":"main"}},"purposes":["build"],"coordinate":"dep:library:1","hash":"{hash}","cache_path":"$sfm-cache/maven/dep/library.jar","provenance":"remote-maven"}}]}}"#
                ),
            )
            .unwrap();
        };
        pin(&jar);

        with_java_analysis_scenario_fixture(
            JavaAnalysisScenarioFixture {
                jdk_source_tree: temporary.path().join("unavailable-jdk"),
                cache_home: CacheHome(cache_root),
                decompiler_runtime_identity: "sfm:scenario_decompiler_runtime@1".to_owned(),
            },
            || {
                let definition = |member: &str| {
                    SymbolShowDefinitionArgs {
                        selector: vec!["dep.External".to_owned(), member.to_owned()],
                        source_path: None,
                        source_root_id: None,
                        line: None,
                        column: None,
                        workspace: workspace.clone(),
                    }
                    .invoke_in(
                        &MinecraftToolchainEnvironment::default(),
                        &CancellationToken::new(),
                        temporary.path(),
                        app_home,
                    )
                    .unwrap()
                };
                for member in ["VALUE", "get()I", "get(I)I"] {
                    let found = definition(member);
                    assert_eq!(found.exit_code(), 0, "{member}");
                    let json = found
                        .render(Some(OutputFormat::Json), false)
                        .unwrap()
                        .unwrap();
                    assert!(json.contains(&format!("dep.External.{member}")), "{json}");
                    assert!(json.contains("External.class"), "{json}");
                }
                let missing = definition("get(J)I");
                assert_eq!(missing.exit_code(), 2);
                let json = missing
                    .render(Some(OutputFormat::Json), false)
                    .unwrap()
                    .unwrap();
                assert!(!json.contains("dep.External.get()I"), "{json}");
                assert!(!json.contains("dep.External.get(I)I"), "{json}");

                fs::write(&jar_path, b"stale cached JAR").unwrap();
                let stale = definition("get()I");
                assert_eq!(stale.exit_code(), 5);
                let json = stale
                    .render(Some(OutputFormat::Json), false)
                    .unwrap()
                    .unwrap();
                assert!(json.contains("java.dependency-artifact-unavailable"));
                assert!(json.contains("checksum does not match"));

                let mut truncated_class = member_classfile();
                truncated_class.pop();
                let truncated_jar = member_classfile_jar(&truncated_class);
                fs::write(&jar_path, &truncated_jar).unwrap();
                pin(&truncated_jar);
                let malformed = definition("get()I");
                assert_eq!(malformed.exit_code(), 5);
                let json = malformed
                    .render(Some(OutputFormat::Json), false)
                    .unwrap()
                    .unwrap();
                assert!(json.contains("selected classfile is invalid"), "{json}");
            },
        );
    }

    fn member_classfile_jar(classfile: &[u8]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file("dep/External.class", SimpleFileOptions::default())
            .unwrap();
        archive.write_all(classfile).unwrap();
        archive.finish().unwrap().into_inner()
    }

    fn member_classfile() -> Vec<u8> {
        let mut bytes = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 61];
        bytes.extend(10_u16.to_be_bytes());
        for entry in [
            "dep/External",
            "java/lang/Object",
            "VALUE",
            "I",
            "get",
            "()I",
            "(I)I",
        ] {
            bytes.push(1);
            bytes.extend(u16::try_from(entry.len()).unwrap().to_be_bytes());
            bytes.extend(entry.as_bytes());
            if entry == "dep/External" || entry == "java/lang/Object" {
                bytes.push(7);
                bytes.extend(
                    if entry == "dep/External" {
                        1_u16
                    } else {
                        3_u16
                    }
                    .to_be_bytes(),
                );
            }
        }
        // Public abstract class, this/super, zero interfaces.
        for word in [0x0421_u16, 2, 4, 0] {
            bytes.extend(word.to_be_bytes());
        }
        // One public static field and two abstract method overloads.
        for word in [
            1_u16, 0x0009, 5, 6, 0, 2, 0x0401, 7, 8, 0, 0x0401, 7, 9, 0, 0,
        ] {
            bytes.extend(word.to_be_bytes());
        }
        bytes
    }

    #[test]
    fn generated_project_location_queries_do_not_acquire_branch_dependencies() {
        let app_home_directory = tempfile::tempdir().expect("isolated application home");
        let app_home = &AppHome(app_home_directory.path().to_path_buf());
        let (temporary, workspace) = generated_project_fixture();
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/1.19.2");
        let resolved = workspace
            .clone()
            .resolve(
                &MinecraftToolchainEnvironment::default(),
                temporary.path(),
                app_home,
                None,
            )
            .unwrap();
        let source_file = resolved
            .workspace
            .files
            .iter()
            .find(|file| file.root_relative_path == "example/Example.java")
            .expect("generated Java source");
        let source_path = source_file.root_relative_path.clone();
        let source_root_id = Some(source_file.root_id.clone());
        let text = fs::read_to_string(&source_file.absolute_path).unwrap();
        let class_column =
            u64::try_from(text.find("class Example").unwrap() + "class ".len() + 1).unwrap();
        let usage_column = u64::try_from(text.rfind("value").unwrap() + 1).unwrap();

        let definition = SymbolShowDefinitionArgs {
            selector: Vec::new(),
            source_path: Some(source_path.clone()),
            source_root_id: source_root_id.clone(),
            line: Some(1),
            column: Some(class_column),
            workspace: workspace.clone(),
        }
        .invoke_in(
            &MinecraftToolchainEnvironment::default(),
            &CancellationToken::new(),
            temporary.path(),
            app_home,
        )
        .expect("generated-project definition at location");
        let definition_json = definition
            .render(Some(OutputFormat::Json), false)
            .unwrap()
            .unwrap();
        assert!(definition_json.contains("project:1.19.2"));
        assert!(definition_json.contains("example.Example"));
        assert!(definition_json.contains("java.jdk-source-unavailable"));
        assert!(!definition_json.contains("\"dependency_index\":"));

        let usages = SymbolListUsagesArgs {
            selector: Vec::new(),
            source_path: Some(source_path),
            source_root_id,
            line: Some(1),
            column: Some(usage_column),
            workspace,
        }
        .invoke_in(
            &MinecraftToolchainEnvironment::default(),
            &CancellationToken::new(),
            temporary.path(),
            app_home,
            None,
        )
        .expect("generated-project usages at location");
        let usage_json = usages
            .render(Some(OutputFormat::Json), false)
            .unwrap()
            .unwrap();
        assert!(usage_json.contains("project:1.19.2"));
        assert!(usage_json.contains("example.Example"));
        assert!(usage_json.contains("java.jdk-source-unavailable"));
        assert!(!usage_json.contains("\"dependency_index\":"));
        assert!(!project_root.join(".gradle").exists());
        assert!(!project_root.join("build").exists());
    }

    #[test]
    fn generated_project_queries_reject_missing_and_invalid_roots() {
        let app_home_directory = tempfile::tempdir().expect("isolated application home");
        let app_home = &AppHome(app_home_directory.path().to_path_buf());
        let (temporary, mut workspace) = generated_project_fixture();
        let project_root = temporary
            .path()
            .join("platform/minecraft/projections/1.19.2");
        let source_path = project_root.join("src/main/java/example/Example.java");
        let source_before = fs::read(&source_path).unwrap();
        let missing_root = temporary.path().join("missing-project");
        workspace.project_root = Some(PathBuf::from("missing-project"));
        let missing = workspace
            .clone()
            .resolve(
                &MinecraftToolchainEnvironment::default(),
                temporary.path(),
                app_home,
                None,
            )
            .err()
            .expect("missing project root must fail");
        assert_eq!(
            missing.downcast_ref::<IoError>().map(IoError::kind),
            Some(ErrorKind::NotFound),
            "{missing:#}"
        );
        assert_eq!(
            missing.to_string(),
            format!("cannot inspect directory '{}'", missing_root.display())
        );
        assert!(!missing_root.exists());
        assert!(!temporary.path().join("sfm-toolchain-data").exists());

        workspace.project_root = Some(PathBuf::from("platform/minecraft/projections/1.19.2"));
        fs::write(
            temporary.path().join("platform/minecraft/projections.json"),
            "not a projection catalog",
        )
        .unwrap();
        let invalid = workspace
            .resolve(
                &MinecraftToolchainEnvironment::default(),
                temporary.path(),
                app_home,
                None,
            )
            .err()
            .expect("malformed project catalog must fail");
        assert!(
            format!("{invalid:#}").contains("invalid projections.json header"),
            "{invalid:#}"
        );
        assert!(!temporary.path().join("sfm-toolchain-data").exists());
        assert!(!project_root.join(".gradle").exists());
        assert!(!project_root.join("build").exists());
        assert_eq!(fs::read(source_path).unwrap(), source_before);
    }
}
