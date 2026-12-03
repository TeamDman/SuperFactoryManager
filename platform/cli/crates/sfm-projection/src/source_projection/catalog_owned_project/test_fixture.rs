use super::super::core_catalog::fixture_catalog_json;
use super::super::core_inputs::authored_input_path;
use super::super::core_release_project_role_fixtures::projected_test_lock;
use super::super::projection_definition::SUPPORTED_TARGETS;
use super::super::sync::sync_catalog_projection;
use super::CollectedCatalogProject;
use super::collect_catalog_project;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::named_root::catalog_projection_root;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::sync::SyncMode;
use eyre::ContextCompat;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

pub(super) const JAVA: &str = "src/main/java/Shared.java";
#[cfg(test)]
pub(super) const ROLE_INPUT: &str = ROLE_OUTPUT;
pub(super) const ROLE_OUTPUT: &str = "gradle/active-role.gradle";
#[cfg(test)]
pub(super) const INACTIVE_ROLE: &str = "gradle/inactive-role.gradle";
#[cfg(test)]
pub(super) const RENDERED_ROLE: &str = RENDERED_OUTPUT;
pub(super) const RENDERED_OUTPUT: &str = "gradle/rendered-role.gradle";
pub(super) const ROLE_BYTES: &[u8] = b"// immutable role\r\n";

pub struct Fixture {
    pub(super) temp: tempfile::TempDir,
    targets: Vec<String>,
    roles: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
}
impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Fixture {
    ///
    /// # Panics
    /// Panics if the temporary repository or fixture inputs cannot be created.
    #[must_use]
    pub fn new() -> Self {
        Self::new_selected(None).unwrap_or_else(|error| panic!("create catalog fixture: {error:#}"))
    }

    ///
    /// # Panics
    /// Panics if the target is unsupported or the fixture cannot be created.
    #[must_use]
    pub fn new_for_target(target: &str) -> Self {
        assert!(SUPPORTED_TARGETS.iter().any(|(id, _)| *id == target));
        Self::new_selected(Some(target))
            .unwrap_or_else(|error| panic!("create catalog fixture for {target}: {error:#}"))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "The fixture defines a complete authored catalog and all of its shared roles."
    )]
    fn new_selected(selected_target: Option<&str>) -> Result<Self> {
        let temp = tempfile::Builder::new()
            .prefix("sfm owned project fixture ")
            .tempdir()?;
        gix::init(temp.path())?;
        fs::write(
            temp.path().join(".gitignore"),
            "/platform/minecraft/projections/scratch/\n",
        )?;
        let core = temp.path().join(CORE_ROOT);
        fs::create_dir_all(core.join("src/main/java"))?;
        fs::write(
            core.join(JAVA),
            "package proof;\n{% if features.review_toggle %}\nclass Shared { int enabled; }\n{% else %}\nclass Shared {}\n{% endif %}\n",
        )?;
        for (relative, bytes) in [
            ("src/main/resources/fixture.bin", &[0, 255, 13, 10][..]),
            (
                "src/generated/resources/fixture.json",
                b"{\"fixture\":true}\n",
            ),
            (
                "src/main/antlr/fixture/Fixture.g4",
                b"grammar Fixture; value: EOF;\n",
            ),
            ("src/gametest/resources/fixture.txt", b"test fixture\n"),
        ] {
            let path = core.join(relative);
            fs::create_dir_all(
                path.parent()
                    .wrap_err("fixture input has no parent directory")?,
            )?;
            fs::write(path, bytes)?;
        }
        let definitions = format!(
            r#"{{"review_toggle":{{"supported_targets":{},"requires":[]}}}}"#,
            facet_json::to_string(
                &SUPPORTED_TARGETS
                    .iter()
                    .map(|(id, _)| *id)
                    .collect::<Vec<_>>()
            )?,
        );
        let mut entries = Vec::new();
        let mut targets = Vec::new();
        let mut roles = BTreeMap::<String, BTreeMap<String, Vec<u8>>>::new();
        for (slot, (target, actual)) in SUPPORTED_TARGETS.iter().enumerate() {
            if selected_target.is_some_and(|selected| selected != *target) {
                continue;
            }
            targets.push((*target).to_owned());
            for environment in ["release", "dev"] {
                let key = Self::key(slot, environment);
                entries.push(format!(
                    r#""{key}":{{"minecraft_version":"{actual}","mod_version":"4.34.0","environment":"{environment}","features":[]}}"#
                ));
            }
            let neo_version = match *target {
                "1.19.2" => "43.4.0",
                "1.19.4" => "45.0.42",
                "1.20" => "46.0.10",
                "1.20.1" => "47.1.65",
                "1.20.2" => "20.2.86",
                "1.20.3" => "20.3.8-beta",
                "1.20.4" => "20.4.231",
                "1.21.0" => "21.0.143",
                "1.21.1" => "21.1.206",
                "26.1.2" => "26.1.2.72",
                other => panic!("unexpected supported target {other}"),
            };
            for (output, bytes) in [
                (
                    "gradle.properties",
                    format!(
                        "minecraft_version={actual}\nneo_version={neo_version}\nmod_version=4.34.0\n"
                    )
                    .into_bytes(),
                ),
                (
                    "settings.gradle",
                    format!("rootProject.name = 'sfm-{target}'\n").into_bytes(),
                ),
                (
                    "sfm-toolchain.lock.json",
                    projected_test_lock(target, 4).to_vec(),
                ),
            ] {
                roles
                    .entry(output.to_owned())
                    .or_default()
                    .insert((*target).to_owned(), bytes);
            }
        }
        for (output, bytes) in [
            (ROLE_OUTPUT, ROLE_BYTES),
            (
                RENDERED_OUTPUT,
                &b"{% if features.review_toggle %}\n// enabled\n{% endif %}\n// rendered role\n"[..],
            ),
            ("build.gradle", &b"// no executable fixture build\n"[..]),
            ("gradlew", &b"fixture wrapper\n"[..]),
            ("gradlew.bat", &b"fixture wrapper\r\n"[..]),
            (
                "gradle/wrapper/gradle-wrapper.properties",
                &b"distributionUrl=https\\://example.invalid/gradle-7.5-bin.zip\n"[..],
            ),
            ("gradle/wrapper/gradle-wrapper.jar", &[0, 255, 42][..]),
        ] {
            for target in &targets {
                roles
                    .entry(output.to_owned())
                    .or_default()
                    .insert(target.clone(), bytes.to_vec());
            }
        }
        fs::write(
            temp.path().join(CATALOG_PATH),
            fixture_catalog_json(&format!("{{{}}}", entries.join(",")), &definitions),
        )?;
        let fixture = Self {
            temp,
            targets,
            roles,
        };
        for output in fixture.roles.keys() {
            fixture.write_role(output)?;
        }
        Ok(fixture)
    }
    #[must_use]
    pub fn key(slot: usize, environment: &str) -> String {
        if environment == "dev" {
            format!("scratch/arbitrary/slot-{slot}")
        } else {
            format!("published/nested/slot-{slot}")
        }
    }
    ///
    /// # Errors
    /// Fails if the fixture cannot collect the requested projection.
    pub fn collect(&self, key: &str) -> Result<CollectedCatalogProject> {
        collect_catalog_project(self.temp.path(), self.temp.path(), key)
    }
    ///
    /// # Panics
    /// Panics if the fixture cannot be collected or synchronized.
    #[expect(
        clippy::must_use_candidate,
        reason = "Fixture callers can publish without inspecting the output path."
    )]
    pub fn publish(&self, key: &str) -> PathBuf {
        self.publish_projection(key)
            .unwrap_or_else(|error| panic!("publish fixture projection {key}: {error:#}"))
    }

    fn publish_projection(&self, key: &str) -> Result<PathBuf> {
        let collected = self.collect(key)?;
        let root = catalog_projection_root(
            &collected.loaded.repo_root,
            &collected.loaded.catalog,
            key,
            &collected.artifacts,
        )?;
        sync_catalog_projection(
            &root,
            collected.identity(),
            &collected.artifacts,
            SyncMode::Apply,
        )?;
        Ok(root)
    }
    fn write_role(&self, output: &str) -> Result<()> {
        let bodies = &self.roles[output];
        let mut template = Vec::new();
        if bodies.len() < self.targets.len() {
            let conditions = bodies
                .keys()
                .map(|target| format!("targets.mc_{}", target.replace('.', "_")))
                .collect::<Vec<_>>()
                .join(" or ");
            writeln!(template, "{{% project_file_if {conditions} %}}")?;
        }
        let first = bodies
            .values()
            .next()
            .wrap_err("fixture role has no target bodies")?;
        if bodies.values().all(|body| body == first) {
            template.extend(first);
        } else {
            for (target, bytes) in bodies {
                let flag = target.replace('.', "_");
                writeln!(template, "{{% if targets.mc_{flag} %}}")?;
                template.extend(bytes);
                if !bytes.ends_with(b"\n") {
                    writeln!(template, "\n{{% no_final_newline %}}")?;
                }
                writeln!(template, "{{% endif %}}")?;
            }
        }
        let path = self.source(output);
        fs::create_dir_all(
            path.parent()
                .wrap_err("fixture role has no parent directory")?,
        )?;
        fs::write(path, template)?;
        Ok(())
    }

    pub(super) fn source(&self, relative: &str) -> PathBuf {
        self.temp.path().join(authored_input_path(relative))
    }
    #[must_use]
    pub fn repository(&self) -> &Path {
        self.temp.path()
    }
    ///
    /// # Errors
    /// Fails if the fixture catalog cannot be loaded.
    pub fn load_catalog(&self) -> Result<CoreCatalog> {
        CoreCatalog::load(self.repository(), self.repository())
    }
    /// Replace only one target's selected project role in this temp fixture.
    /// The fixture authors the override at its canonical output path.
    ///
    /// # Errors
    /// Fails if the requested role cannot be represented or written.
    pub fn set_project_file_for(
        &mut self,
        target: &str,
        output: &str,
        input: &str,
        bytes: &[u8],
        template: bool,
    ) -> Result<()> {
        self.set_project_files_for(target, [(output, input, bytes, template)])
    }

    /// Import the canonical roles selected by a fixture target.
    ///
    /// # Errors
    /// Fails if the requested roles cannot be represented or written.
    pub fn set_project_files_for<'a>(
        &mut self,
        target: &str,
        files: impl IntoIterator<Item = (&'a str, &'a str, &'a [u8], bool)>,
    ) -> Result<()> {
        ensure!(
            SUPPORTED_TARGETS.iter().any(|(id, _)| *id == target),
            "fixture override has an unknown target"
        );
        for (output, input, bytes, _template) in files {
            ProjectionName::validate(output)?;
            ensure!(
                input == output,
                "fixture roles use their canonical source path"
            );
            self.roles
                .entry(output.to_owned())
                .or_default()
                .insert(target.to_owned(), bytes.to_vec());
            self.write_role(output)?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub(super) fn root(&self, key: &str) -> PathBuf {
        self.temp
            .path()
            .join("platform/minecraft/projections")
            .join(key)
    }
}
