//! Read-only discovery and one-file rendering through the projection catalog.
//!
//! These commands never consult the legacy selection manifest or historical
//! source overlays. Rendering one authored text file is a template proof, not a complete
//! project generation, release-compatibility proof, or compilation operation.

use crate::cli::output::CliOutput;
use crate::paths::AppHome;
use crate::source_projection::checked_path::validate_relative_path;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_catalog::CoreCatalog as LoadedCatalog;
use crate::source_projection::core_catalog::read_bounded_catalog_input;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::core_inputs::CoreProjectInputs;
use crate::source_projection::core_inputs::authored_input_path;
use crate::source_projection::core_inputs::render_core_input;
use crate::source_projection::core_inputs::select_core_inputs;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::provenance::sha256;
use crate::source_projection::render_java_source;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use figue::{self as args};
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;

const CORE_ROOT: &str = "platform/minecraft/core-liquid-template";
const CATALOG_SCOPE: &str = "read_only_projection_catalog_inspection";
const RENDER_SCOPE: &str = "read_only_single_java_template_proof_not_project_generation_or_build";
const TEXT_RENDER_SCOPE: &str =
    "read_only_selected_text_template_proof_not_project_generation_or_build";

#[derive(Debug, Facet)]
pub struct SourceListArgs {
    /// Repository root containing projections.json and the core template tree.
    /// Defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
}

#[derive(Debug, Facet)]
pub struct SourceShowArgs {
    /// Repository root containing projections.json and the core template tree.
    /// Defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Exact nested projection key, such as sfm-dev/mc-1.19.2.
    #[facet(args::named)]
    pub projection: String,
}

#[derive(Debug, Facet)]
pub struct SourceRenderArgs {
    /// Repository root containing projections.json and the core template tree.
    /// Defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Exact nested projection key, such as sfm-dev/mc-1.19.2.
    #[facet(args::named)]
    pub projection: String,
    /// Core-relative Java source or selected project text template, such as settings.gradle.
    #[facet(args::named)]
    pub file: String,
}

#[derive(Debug, Facet)]
struct CatalogInputsReport {
    catalog_path: String,
    catalog_sha256: String,
    feature_definitions_sha256: String,
}

#[derive(Debug, Facet)]
struct ProjectionSummary {
    projection_key: String,
    target_id: String,
    minecraft_version: String,
    mod_version: String,
    environment: String,
    enabled_features: Vec<String>,
    feature_flags: BTreeMap<String, bool>,
    context_identity: String,
    project_dir: String,
}

#[derive(Debug, Facet)]
struct SourceListReport {
    schema: String,
    scope: String,
    inputs: CatalogInputsReport,
    projections: Vec<ProjectionSummary>,
}

#[derive(Debug, Facet)]
struct SourceShowReport {
    schema: String,
    scope: String,
    inputs: CatalogInputsReport,
    projection: ProjectionSummary,
    template_context: ProjectionContext,
}

#[derive(Debug, Facet)]
struct SourceRenderReport {
    schema: String,
    scope: String,
    inputs: CatalogInputsReport,
    projection: ProjectionSummary,
    template_context: ProjectionContext,
    core_relative_file: String,
    selected_output_path: String,
    source_path: String,
    source_sha256: String,
    rendered_sha256: String,
    rendered_content: String,
    writes_performed: bool,
    full_project_generated: bool,
    compiled: bool,
}

impl SourceListArgs {
    /// List validated contexts without creating or updating any projection.
    ///
    /// # Errors
    ///
    /// Rejects unsafe roots, oversized/malformed inputs, invalid feature
    /// definitions, or any invalid entry anywhere in the catalog.
    pub(super) fn invoke_in(self, invocation_dir: &Path, app_home: &AppHome) -> Result<CliOutput> {
        Ok(CliOutput::facet(list_report_with_app_home(
            &self,
            invocation_dir,
            Some(app_home),
        )?))
    }
}

impl SourceShowArgs {
    /// Show the resolved context of an exact projection, without writing.
    ///
    /// # Errors
    ///
    /// Rejects invalid catalog/registry inputs, unsafe roots, and unknown keys.
    pub(super) fn invoke_in(self, invocation_dir: &Path, app_home: &AppHome) -> Result<CliOutput> {
        Ok(CliOutput::facet(show_report_with_app_home(
            &self,
            invocation_dir,
            Some(app_home),
        )?))
    }
}

impl SourceRenderArgs {
    /// Render only the requested authored text file into a typed stdout report.
    /// No output directory, provenance manifest, Gradle task, or JAR is written.
    ///
    /// # Errors
    ///
    /// File guards apply before the selected text is rendered.
    /// Rejects invalid inputs/keys, unsafe or missing files, oversized
    /// source bytes, malformed directives, and unknown context references.
    pub(super) fn invoke_in(self, invocation_dir: &Path, app_home: &AppHome) -> Result<CliOutput> {
        Ok(CliOutput::facet(render_report_with_app_home(
            &self,
            invocation_dir,
            Some(app_home),
        )?))
    }
}

#[cfg(test)]
fn list_report(args: &SourceListArgs, invocation_dir: &Path) -> Result<SourceListReport> {
    list_report_with_app_home(args, invocation_dir, None)
}

fn list_report_with_app_home(
    args: &SourceListArgs,
    invocation_dir: &Path,
    app_home: Option<&AppHome>,
) -> Result<SourceListReport> {
    let loaded = load_catalog_for(args.repo_root.as_deref(), invocation_dir, app_home)?;
    let projections = loaded
        .catalog
        .0
        .keys()
        .map(|key| projection_summary(&loaded, key))
        .collect::<Result<_>>()?;
    Ok(SourceListReport {
        schema: "sfm:source_projection_list@1".to_owned(),
        scope: CATALOG_SCOPE.to_owned(),
        inputs: inputs_report(&loaded),
        projections,
    })
}

#[cfg(test)]
fn show_report(args: &SourceShowArgs, invocation_dir: &Path) -> Result<SourceShowReport> {
    show_report_with_app_home(args, invocation_dir, None)
}

fn show_report_with_app_home(
    args: &SourceShowArgs,
    invocation_dir: &Path,
    app_home: Option<&AppHome>,
) -> Result<SourceShowReport> {
    let loaded = load_catalog_for(args.repo_root.as_deref(), invocation_dir, app_home)?;
    Ok(SourceShowReport {
        schema: "sfm:source_projection_show@1".to_owned(),
        scope: CATALOG_SCOPE.to_owned(),
        inputs: inputs_report(&loaded),
        projection: projection_summary(&loaded, &args.projection)?,
        template_context: loaded.context(&args.projection)?,
    })
}

#[cfg(test)]
fn render_report(args: &SourceRenderArgs, invocation_dir: &Path) -> Result<SourceRenderReport> {
    render_report_with_app_home(args, invocation_dir, None)
}

fn render_report_with_app_home(
    args: &SourceRenderArgs,
    invocation_dir: &Path,
    app_home: Option<&AppHome>,
) -> Result<SourceRenderReport> {
    validate_relative_path(&args.file)?;
    let loaded = load_catalog_for(args.repo_root.as_deref(), invocation_dir, app_home)?;
    let context = loaded.context(&args.projection)?;
    let inventory =
        CoreFileInventory::discover_paths(&loaded.repo_root.join(CORE_ROOT), [args.file.clone()])?;
    let selected = select_core_inputs(
        &CoreProjectInputs::for_catalog(&loaded)?,
        &context,
        &inventory,
    )?;
    let (output, input) = selected
        .inputs
        .iter()
        .find(|(_, input)| input.input == args.file)
        .ok_or_else(|| eyre::eyre!("source preview requires a selected file: {}", args.file))?;
    let java = Path::new(output)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("java"));
    let source_path = authored_input_path(&args.file);
    let source = read_bounded_catalog_input(&loaded.repo_root, &source_path)?;
    let (source, rendered) = if java {
        let text = from_utf8(&source).wrap_err("core source template is not UTF-8")?;
        let (bom, text) = text
            .strip_prefix('\u{feff}')
            .map_or(("", text), |body| ("\u{feff}", body));
        let body = render_java_source(text, &context)
            .wrap_err_with(|| format!("could not render core source template {}", args.file))?;
        (source, format!("{bom}{body}"))
    } else {
        let artifact = render_core_input(output, input, source, &context)?;
        let rendered =
            String::from_utf8(artifact.output_bytes).wrap_err("rendered text is not UTF-8")?;
        (artifact.source_bytes, rendered)
    };
    Ok(SourceRenderReport {
        schema: "sfm:source_projection_render@1".to_owned(),
        scope: if java {
            RENDER_SCOPE
        } else {
            TEXT_RENDER_SCOPE
        }
        .to_owned(),
        inputs: inputs_report(&loaded),
        projection: projection_summary(&loaded, &args.projection)?,
        template_context: context,
        core_relative_file: args.file.clone(),
        selected_output_path: output.clone(),
        source_path,
        source_sha256: sha256(&source),
        rendered_sha256: sha256(rendered.as_bytes()),
        rendered_content: rendered,
        writes_performed: false,
        full_project_generated: false,
        compiled: false,
    })
}

fn inputs_report(catalog: &LoadedCatalog) -> CatalogInputsReport {
    CatalogInputsReport {
        catalog_path: CATALOG_PATH.to_owned(),
        catalog_sha256: catalog.catalog_sha256().to_owned(),
        feature_definitions_sha256: catalog.feature_definitions_sha256().to_owned(),
    }
}

fn projection_summary(catalog: &LoadedCatalog, key: &str) -> Result<ProjectionSummary> {
    let entry = catalog.catalog.entry(key)?;
    let mut enabled_features = entry.features.clone();
    enabled_features.sort();
    Ok(ProjectionSummary {
        projection_key: key.to_owned(),
        target_id: entry.target_id()?.to_owned(),
        minecraft_version: entry.minecraft_version.clone(),
        mod_version: entry.mod_version.to_string(),
        environment: entry.environment.as_str().to_owned(),
        enabled_features,
        feature_flags: entry.feature_flags(&catalog.feature_registry)?,
        context_identity: catalog.catalog.context_identity(key)?,
        project_dir: catalog
            .catalog
            .project_dir(key)?
            .to_string_lossy()
            .replace('\\', "/"),
    })
}

#[cfg(test)]
fn load_catalog(repo_root: &Path, invocation_dir: &Path) -> Result<LoadedCatalog> {
    LoadedCatalog::load(repo_root, invocation_dir)
}

fn load_catalog_for(
    repo_root: Option<&Path>,
    invocation_dir: &Path,
    app_home: Option<&AppHome>,
) -> Result<LoadedCatalog> {
    match app_home {
        Some(app_home) => {
            LoadedCatalog::load_for_invocation_with_app_home(repo_root, invocation_dir, app_home)
        }
        None => LoadedCatalog::load_for_invocation(repo_root, invocation_dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::output::OutputFormat;
    use crate::source_projection::core_catalog::MAX_CATALOG_INPUT_BYTES as MAX_INPUT_BYTES;
    use crate::source_projection::core_catalog::fixture_catalog_json;
    use crate::source_projection::legacy_test_fixture::read;
    use std::collections::BTreeSet;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    const JAVA_PATH: &str = "src/main/java/example/Example.java";
    const ITEM_PATH: &str =
        "src/main/java/ca/teamdman/sfm/common/resourcetype/ItemResourceType.java";
    const REGISTRY: &str = r#"{"alpha":{"supported_targets":["1.19.2","1.20.1"],"requires":[]},"beta":{"supported_targets":["1.19.2"],"requires":["alpha"]}}"#;
    const CATALOG: &str = r#"{"release/example":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"release","features":[]},"dev/example":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":["alpha","beta"]},"dev/old-package-new-loader":{"minecraft_version":"1.20.1","mod_version":"4.34.0","environment":"dev","features":["alpha"]}}"#;
    const TEMPLATE: &str = "{% case minecraft_version %}\n{% when \"1.19.2\" %}\nimport old.Handler;\n{% else %}\nimport new.Handler;\n{% endcase %}\n{% if features.beta %}\nclass Example { String text = \"{{ untouched }}\"; }\n{% else %}\nclass Example {}\n{% endif %}\n";

    struct Fixture {
        temp: tempfile::TempDir,
        repo: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let repo = temp.path().join("repository");
            let fixture = Self { temp, repo };
            fixture.write_catalog(CATALOG, REGISTRY);
            fixture.write(&format!("{CORE_ROOT}/{JAVA_PATH}"), TEMPLATE.as_bytes());
            // This deliberately invalid legacy file must never be opened by
            // list/show/render; a snapshot is not a template input.
            fixture.write("platform/minecraft/source-projection.json", b"not JSON");
            fixture
        }

        fn write_catalog(&self, projections: &str, features: &str) {
            self.write(
                CATALOG_PATH,
                fixture_catalog_json(projections, features).as_bytes(),
            );
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.repo.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn render_args(&self, projection: &str) -> SourceRenderArgs {
            SourceRenderArgs {
                repo_root: Some(self.repo.clone()),
                projection: projection.to_owned(),
                file: JAVA_PATH.to_owned(),
            }
        }
    }

    #[test]
    fn list_and_show_resolve_explicit_flags_without_reading_legacy_inputs() {
        let fixture = Fixture::new();
        let before = fs::read(fixture.repo.join(CATALOG_PATH)).unwrap();
        let list = list_report(
            &SourceListArgs {
                repo_root: Some(fixture.repo.clone()),
            },
            fixture.temp.path(),
        )
        .unwrap();
        assert_eq!(list.scope, CATALOG_SCOPE);
        assert_eq!(list.projections.len(), 3);
        assert_eq!(list.inputs.catalog_sha256, sha256(&before));
        let show = show_report(
            &SourceShowArgs {
                repo_root: Some(fixture.repo.clone()),
                projection: "release/example".to_owned(),
            },
            fixture.temp.path(),
        )
        .unwrap();
        assert_eq!(
            show.projection.project_dir,
            "platform/minecraft/projections/release/example"
        );
        assert!(!show.template_context.features["alpha"]);
        assert!(!show.template_context.features["beta"]);
        assert_eq!(show.template_context.projection_key, "release/example");
        assert_eq!(show.template_context.preset, "release/example");
        assert_eq!(show.template_context.environment, "release");
        assert_eq!(fs::read(fixture.repo.join(CATALOG_PATH)).unwrap(), before);
        assert!(!fixture.repo.join("platform/minecraft/projections").exists());
    }

    #[test]
    fn read_only_render_proves_only_one_file_and_preserves_opaque_java() {
        let fixture = Fixture::new();
        let before = fs::read(fixture.repo.join(format!("{CORE_ROOT}/{JAVA_PATH}"))).unwrap();
        let release =
            render_report(&fixture.render_args("release/example"), fixture.temp.path()).unwrap();
        assert_eq!(
            release.rendered_content,
            "import old.Handler;\nclass Example {}\n"
        );
        assert_eq!(release.scope, RENDER_SCOPE);
        assert!(!release.writes_performed && !release.full_project_generated && !release.compiled);
        let dev = render_report(&fixture.render_args("dev/example"), fixture.temp.path()).unwrap();
        assert_eq!(
            dev.rendered_content,
            "import old.Handler;\nclass Example { String text = \"{{ untouched }}\"; }\n"
        );
        assert_ne!(release.rendered_sha256, dev.rendered_sha256);
        assert_eq!(release.source_sha256, sha256(&before));
        assert_eq!(
            fs::read(fixture.repo.join(format!("{CORE_ROOT}/{JAVA_PATH}"))).unwrap(),
            before
        );
        assert!(!fixture.repo.join("platform/minecraft/projections").exists());
        let app_home = AppHome(fixture.temp.path().join("unused-app-home"));
        let output = fixture
            .render_args("dev/example")
            .invoke_in(fixture.temp.path(), &app_home)
            .unwrap()
            .render(Some(OutputFormat::Json), false)
            .unwrap()
            .unwrap();
        let output_report: SourceRenderReport = facet_json::from_str(&output).unwrap();
        assert!(!output_report.compiled);
        assert_eq!(output_report.schema, "sfm:source_projection_render@1");
    }

    #[test]
    fn minecraft_1_21_and_neoforge_1_20_1_have_exact_contexts() {
        let fixture = Fixture::new();
        let loaded = load_catalog(&fixture.repo, fixture.temp.path()).unwrap();
        let context = loaded.context("dev/old-package-new-loader").unwrap();
        assert_eq!(context.minecraft_version, "1.20.1");
        assert!(context.targets["mc_1_20_1"]);
        assert!(context.targets["neoforge"]);
        assert!(!context.targets["forge"]);
        assert_eq!(
            context.targets.values().filter(|enabled| **enabled).count(),
            2
        );
        let rewritten = CATALOG
            .replace("1.20.1", "1.21")
            .replace("\"features\":[\"alpha\"]", "\"features\":[]");
        fixture.write_catalog(&rewritten, REGISTRY);
        let loaded = load_catalog(&fixture.repo, fixture.temp.path()).unwrap();
        let context = loaded.context("dev/old-package-new-loader").unwrap();
        assert_eq!(context.minecraft_version, "1.21");
        assert!(context.targets["mc_1_21_0"]);
    }

    #[test]
    fn root_text_preview_obeys_file_membership() {
        let fixture = Fixture::new();
        let path = "optional.ps1";
        fixture.write(
            &format!("{CORE_ROOT}/{path}"),
            b"{% project_file_if features.beta %}\nwrite-output 1\n",
        );
        let mut args = fixture.render_args("dev/example");
        args.file = path.to_owned();
        assert_eq!(
            render_report(&args, fixture.temp.path())
                .unwrap()
                .rendered_content,
            "write-output 1\n"
        );
        args.projection = "release/example".to_owned();
        drop(render_report(&args, fixture.temp.path()).unwrap_err());
    }

    #[test]
    fn standalone_java_preview_checks_the_guard_after_a_byte_order_mark() {
        let fixture = Fixture::new();
        fixture.write(
            &format!("{CORE_ROOT}/{JAVA_PATH}"),
            "\u{feff}{% project_file_if features.beta %}\r\nclass Example {}\r\n".as_bytes(),
        );
        let included =
            render_report(&fixture.render_args("dev/example"), fixture.temp.path()).unwrap();
        assert_eq!(included.rendered_content, "\u{feff}class Example {}\r\n");
        drop(
            render_report(&fixture.render_args("release/example"), fixture.temp.path())
                .unwrap_err(),
        );
    }

    #[test]
    fn non_java_preview_renders_selected_template_without_writes() {
        let fixture = Fixture::new();
        let path = "src/main/antlr/proof/Proof.g4";
        fixture.write(&format!("{CORE_ROOT}/{path}"), TEMPLATE.as_bytes());
        let mut args = fixture.render_args("dev/example");
        args.file = path.to_owned();
        let report = render_report(&args, fixture.temp.path()).unwrap();
        assert_eq!(report.scope, TEXT_RENDER_SCOPE);
        assert_eq!(
            report.rendered_content,
            "import old.Handler;\nclass Example { String text = \"{{ untouched }}\"; }\n"
        );
        assert!(!report.writes_performed && !report.compiled && !report.full_project_generated);
        assert!(!fixture.repo.join("platform/minecraft/projections").exists());
    }

    #[test]
    fn preview_uses_the_authored_path_directive() {
        let fixture = Fixture::new();
        let path = "src/main/antlr/proof/Proof.g4";
        let alternate = "src/main/antlr/other/Proof.g4";
        fixture.write(
            &format!("{CORE_ROOT}/{path}"),
            format!("{{% project_file_path_if features.beta '{alternate}' %}}\ngrammar Proof;\n")
                .as_bytes(),
        );
        let mut args = fixture.render_args("dev/example");
        args.file = path.to_owned();
        let report = render_report(&args, fixture.temp.path()).unwrap();
        assert_eq!(report.selected_output_path, alternate);
        assert_eq!(report.rendered_content, "grammar Proof;\n");
    }

    #[test]
    fn non_java_preview_refuses_inactive_and_opaque_inputs_before_reading() {
        let fixture = Fixture::new();
        let mut args = fixture.render_args("release/example");
        args.file = "src/main/antlr/proof/Proof.g4".to_owned();
        fixture.write(
            &format!("{CORE_ROOT}/{}", args.file),
            b"{% project_file_if features.beta %}\ngrammar Proof;\n",
        );
        assert!(
            render_report(&args, fixture.temp.path())
                .unwrap_err()
                .to_string()
                .contains("selected file")
        );
        args.file = "src/main/resources/opaque.png".to_owned();
        fixture.write(&format!("{CORE_ROOT}/{}", args.file), b"\xff");
        assert!(
            render_report(&args, fixture.temp.path())
                .unwrap_err()
                .to_string()
                .contains("not UTF-8")
        );
    }

    #[test]
    fn selected_text_still_obeys_its_file_guard() {
        let fixture = Fixture::new();
        let path = "src/main/antlr/proof/Proof.g4";
        fixture.write(
            &format!("{CORE_ROOT}/{path}"),
            b"{% project_file_if features.beta %}\ngrammar Proof;\n",
        );
        let mut args = fixture.render_args("release/example");
        args.file = path.to_owned();
        drop(render_report(&args, fixture.temp.path()).unwrap_err());
        args.projection = "dev/example".to_owned();
        assert_eq!(
            render_report(&args, fixture.temp.path())
                .unwrap()
                .rendered_content,
            "grammar Proof;\n"
        );
    }

    #[test]
    fn text_preview_observes_size_and_utf8_bounds() {
        let fixture = Fixture::new();
        let mut args = fixture.render_args("dev/example");
        args.file = "src/main/antlr/proof/Proof.g4".to_owned();
        fixture.write(&format!("{CORE_ROOT}/{}", args.file), b"grammar Proof;\n");
        assert_eq!(
            render_report(&args, fixture.temp.path())
                .unwrap()
                .rendered_content,
            "grammar Proof;\n"
        );
        fixture.write(&format!("{CORE_ROOT}/{}", args.file), b"\xff");
        assert!(
            render_report(&args, fixture.temp.path())
                .unwrap_err()
                .to_string()
                .contains("not UTF-8")
        );
        fixture.write(
            &format!("{CORE_ROOT}/{}", args.file),
            &vec![b' '; usize::try_from(MAX_INPUT_BYTES + 1).unwrap()],
        );
        assert!(
            render_report(&args, fixture.temp.path())
                .unwrap_err()
                .to_string()
                .contains("exceeds")
        );
    }

    #[test]
    fn repository_dot_resolves_against_invocation_directory() {
        let fixture = Fixture::new();
        let report = list_report(
            &SourceListArgs {
                repo_root: Some(PathBuf::from(".")),
            },
            &fixture.repo,
        )
        .unwrap();
        assert_eq!(report.projections.len(), 3);
        let report = list_report(
            &SourceListArgs {
                repo_root: Some(PathBuf::from("repository")),
            },
            fixture.temp.path(),
        )
        .unwrap();
        assert_eq!(report.projections.len(), 3);
    }

    #[test]
    fn malformed_unknown_and_duplicate_metadata_fail_closed() {
        let fixture = Fixture::new();
        for bytes in [b"not JSON".as_slice(), b"\xff".as_slice()] {
            fixture.write(CATALOG_PATH, bytes);
            drop(load_catalog(&fixture.repo, fixture.temp.path()).unwrap_err());
        }
        for invalid in [
            "not JSON".to_owned(),
            REGISTRY.replace("\"requires\":[]", "\"requires\":[],\"unexpected\":true"),
            REGISTRY.replace(
                "\"alpha\":",
                "\"alpha\":{\"supported_targets\":[\"1.19.2\"],\"requires\":[]},\"alpha\":",
            ),
            REGISTRY.replace("\"alpha\":", "\"Alpha\":"),
        ] {
            fixture.write_catalog(CATALOG, &invalid);
            assert!(
                load_catalog(&fixture.repo, fixture.temp.path()).is_err(),
                "accepted {invalid}"
            );
        }
    }

    #[test]
    fn unknown_unsupported_and_missing_prerequisite_flags_fail_every_command() {
        let fixture = Fixture::new();
        for invalid in [
            CATALOG.replace("\"alpha\",\"beta\"", "\"typo\""),
            CATALOG.replace("\"alpha\",\"beta\"", "\"beta\""),
            CATALOG.replace(
                "\"features\":[\"alpha\"]",
                "\"features\":[\"alpha\",\"beta\"]",
            ),
        ] {
            fixture.write_catalog(&invalid, REGISTRY);
            assert!(
                load_catalog(&fixture.repo, fixture.temp.path()).is_err(),
                "accepted {invalid}"
            );
            drop(
                render_report(&fixture.render_args("release/example"), fixture.temp.path())
                    .unwrap_err(),
            );
        }
    }

    #[test]
    fn feature_registry_rejects_unknown_targets_dependencies_repetitions_and_cycles() {
        let fixture = Fixture::new();
        for invalid in [
            REGISTRY.replace("\"1.20.1\"", "\"unsupported\""),
            REGISTRY.replace("\"requires\":[\"alpha\"]", "\"requires\":[\"missing\"]"),
            REGISTRY.replace(
                "\"requires\":[\"alpha\"]",
                "\"requires\":[\"alpha\",\"alpha\"]",
            ),
            REGISTRY.replace("\"1.19.2\",\"1.20.1\"", "\"1.19.2\",\"1.19.2\""),
            REGISTRY.replace("\"requires\":[\"alpha\"]", "\"requires\":[\"beta\"]"),
            REGISTRY.replace(
                "\"supported_targets\":[\"1.19.2\",\"1.20.1\"]",
                "\"supported_targets\":[]",
            ),
            REGISTRY.replace(
                "\"supported_targets\":[\"1.19.2\"],\"requires\":[\"alpha\"]",
                "\"supported_targets\":[\"26.1.2\"],\"requires\":[\"alpha\"]",
            ),
        ] {
            fixture.write_catalog(CATALOG, &invalid);
            assert!(
                load_catalog(&fixture.repo, fixture.temp.path()).is_err(),
                "accepted {invalid}"
            );
        }
    }

    #[test]
    fn unsafe_missing_non_java_and_unknown_projection_requests_fail() {
        let fixture = Fixture::new();
        for file in [
            "../escape.java",
            "src/../../escape.java",
            "/absolute.java",
            "src\\Example.java",
            "src/main/java/CON.java",
            "src/missing.java",
            "build.gradle",
            "src/main/java/Example.JAVA",
        ] {
            let mut args = fixture.render_args("dev/example");
            args.file = file.to_owned();
            assert!(
                render_report(&args, fixture.temp.path()).is_err(),
                "accepted {file}"
            );
        }
        drop(render_report(&fixture.render_args("missing/key"), fixture.temp.path()).unwrap_err());
        drop(load_catalog(&fixture.repo.join(".."), fixture.temp.path()).unwrap_err());
        fixture.write(
            &format!("{CORE_ROOT}/{JAVA_PATH}"),
            b"{% if features.not_registered %}\nclass Bad {}\n{% endif %}\n",
        );
        drop(render_report(&fixture.render_args("dev/example"), fixture.temp.path()).unwrap_err());
    }

    #[test]
    fn catalog_registry_and_source_reads_are_bounded() {
        let fixture = Fixture::new();
        let oversized = vec![b' '; usize::try_from(MAX_INPUT_BYTES + 1).unwrap()];
        let old = fs::read(fixture.repo.join(CATALOG_PATH)).unwrap();
        fixture.write(CATALOG_PATH, &oversized);
        drop(load_catalog(&fixture.repo, fixture.temp.path()).unwrap_err());
        fixture.write(CATALOG_PATH, &old);
        fixture.write(&format!("{CORE_ROOT}/{JAVA_PATH}"), &oversized);
        drop(render_report(&fixture.render_args("dev/example"), fixture.temp.path()).unwrap_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_catalog_registry_and_core_source() {
        let fixture = Fixture::new();
        let external = fixture.temp.path().join("external");
        fs::write(&external, TEMPLATE).unwrap();
        for path in [CATALOG_PATH, &format!("{CORE_ROOT}/{JAVA_PATH}")] {
            let local = fixture.repo.join(path);
            let old = fs::read(&local).unwrap();
            fs::remove_file(&local).unwrap();
            symlink(&external, &local).unwrap();
            assert!(
                render_report(&fixture.render_args("dev/example"), fixture.temp.path()).is_err()
            );
            fs::remove_file(&local).unwrap();
            fs::write(local, old).unwrap();
        }
    }

    #[test]
    fn real_core_item_resource_type_renders_catalog_contexts_against_release_witnesses() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(4)
            .unwrap();
        let loaded = load_catalog(repo, repo).unwrap();
        assert_eq!(
            loaded.catalog.0.len(),
            30,
            "catalog must cover dev and both named releases for all ten Minecraft targets"
        );
        let mut contexts = BTreeMap::<String, usize>::new();
        let mut targets = BTreeMap::<String, BTreeSet<String>>::new();
        for (key, entry) in &loaded.catalog.0 {
            let namespace = key.split_once('/').unwrap().0;
            *contexts.entry(namespace.to_owned()).or_default() += 1;
            let report = render_report(
                &SourceRenderArgs {
                    repo_root: Some(repo.to_path_buf()),
                    projection: key.clone(),
                    file: ITEM_PATH.to_owned(),
                },
                repo,
            )
            .unwrap();
            let witness_path = format!(
                "platform/minecraft/mc-version/{}/{ITEM_PATH}",
                entry.target_id().unwrap()
            );
            let witness = String::from_utf8(read(repo, &witness_path).unwrap()).unwrap();
            // Keep historical witnesses immutable; allow only the reviewed
            // 26.1.2 signature layout change, not arbitrary normalization.
            let mut expected = normalize_source(&witness);
            if entry.minecraft_version == "26.1.2" {
                let signature = "public boolean isValid(int index, ItemResource resource) {";
                assert_eq!(expected.matches(signature).count(), 1);
                expected = expected.replacen(
                    signature,
                    "public boolean isValid(\n                    int index,\n                    ItemResource resource\n            ) {",
                    1,
                );
            }
            assert_eq!(
                normalize_source(&report.rendered_content),
                expected,
                "core template differs from test-only release witness for `{key}`"
            );
            assert!(report.source_path.starts_with(CORE_ROOT));
            targets
                .entry(entry.target_id().unwrap().to_owned())
                .or_default()
                .insert(entry.environment.as_str().to_owned());
        }
        assert_eq!(
            contexts,
            BTreeMap::from([
                ("sfm-dev".to_owned(), 10),
                ("sfm-4.34.0".to_owned(), 10),
                ("sfm-4.35.0".to_owned(), 10),
            ])
        );
        assert_eq!(contexts["sfm-dev"] + contexts["sfm-4.34.0"], 20);
        assert_eq!(targets.len(), 10);
        for (target, environments) in targets {
            assert_eq!(
                environments,
                BTreeSet::from(["dev".to_owned(), "release".to_owned()]),
                "missing environment for {target}"
            );
        }
    }

    fn normalize_source(source: &str) -> String {
        let normalized = source.replace("\r\n", "\n");
        normalized.strip_prefix("// GENERATED by sfm-propagate-changes; edit the primary source or reconcile this file.\n").unwrap_or(&normalized).to_owned()
    }
}

#[cfg(test)]
mod changelog_order_tests {
    use super::*;
    use crate::source_projection::legacy_test_fixture::read;
    use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
    use std::fs;

    #[test]
    fn current_release_links_precede_version_history_and_feature_off_bytes_are_preserved() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(4)
            .unwrap();
        let loaded = LoadedCatalog::load(repo, repo).unwrap();
        let file = "src/main/resources/assets/sfm/template_programs/changelog.sfml";
        let source = fs::read_to_string(repo.join(CORE_ROOT).join(file)).unwrap();
        for (target, _) in SUPPORTED_TARGETS {
            let release = format!("sfm-4.35.0/mc-{target}");
            let rendered = render_report(
                &SourceRenderArgs {
                    repo_root: Some(repo.to_path_buf()),
                    projection: release.clone(),
                    file: file.into(),
                },
                repo,
            )
            .unwrap();
            let text = &rendered.rendered_content;
            let heading = "---- 4.35.0 ----";
            let (links, history) = text.split_once(heading).expect("missing 4.35.0 heading");
            assert!(links.contains("https://discord.gg/5mbUY3mu6m"), "{release}");
            assert!(
                links.contains("https://github.com/sponsors/TeamDman"),
                "{release}"
            );
            let (notes, _) = history
                .split_once("---- 4.34.0 ----")
                .expect("missing 4.34.0 heading");
            assert!(notes.contains("Fix SFM recipe IDs"), "{release}");
            assert!(
                notes.contains("Keep later destinations receiving resources"),
                "{release}"
            );

            let baseline = format!("sfm-4.34.0/mc-{target}");
            let mut context = loaded.context(&baseline).unwrap();
            let historical = read(
                repo,
                &format!("platform/minecraft/mc-version/{target}/{file}"),
            )
            .unwrap();
            let rendered_baseline = render_java_source(&source, &context).unwrap();
            assert!(
                rendered_baseline.as_bytes() == historical,
                "{baseline} changelog differs from its committed baseline"
            );

            context
                .features
                .insert("quantity_sensitive_extraction_progress".into(), true);
            let partial = render_java_source(&source, &context).unwrap();
            let (links, history) = partial
                .split_once(heading)
                .expect("the extraction fix needs a release section");
            assert!(
                links.contains("https://discord.gg/5mbUY3mu6m"),
                "{baseline}"
            );
            let (notes, _) = history.split_once("---- 4.34.0 ----").unwrap();
            assert!(
                notes.contains("Keep later destinations receiving resources"),
                "{baseline}"
            );
            assert!(!notes.contains("Fix SFM recipe IDs"), "{baseline}");
        }
    }
}
