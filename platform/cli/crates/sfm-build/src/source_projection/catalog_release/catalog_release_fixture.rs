use super::CatalogReleasePlan;
use super::CatalogReleaseRequest;
use super::CatalogReleaseVersion;
use super::catalog_release_plan::CHANGELOG;
use crate::cancellation::CancellationToken;
use crate::gradle_dot_properties_file_content::test_content;
use crate::mod_version::ModVersion;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::core_features::CoreFeatureDefinition;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::projection_definitions::CATALOG_PATH;
use eyre::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub const BEHAVIOR: &str = "retained_behavior";
pub const FRONT_MATTER: &str =
    "NAME \"Changelog\"\r\n-- SFM Discord:\r\n-- https://discord.gg/5mbUY3mu6m\r\n\r\n";
pub const SECTION: &str = "---- 4.35.0 ----\r\n-- Selected release change.\r\n\r\n";

pub struct CatalogReleaseFixture {
    pub owned: Fixture,
    target: String,
    upstream: String,
    pub key: String,
    pub dev_key: String,
}

impl CatalogReleaseFixture {
    /// # Errors
    /// Returns an error if the release projection fixture cannot be created.
    pub fn new(target: &str) -> Result<Self> {
        let slot = SUPPORTED_TARGETS
            .iter()
            .position(|(id, _)| *id == target)
            .ok_or_else(|| eyre::eyre!("unknown fixture target {target}"))?;
        let upstream = SUPPORTED_TARGETS[slot].1.to_owned();
        let mut fixture = Self {
            owned: Fixture::new_for_target(target),
            target: target.to_owned(),
            upstream,
            key: Fixture::key(slot, "release"),
            dev_key: Fixture::key(slot, "dev"),
        };
        let neo_version = match target {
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
            other => {
                eyre::bail!("unexpected supported target {other}");
            }
        };
        fixture.set_properties(&format!(
            "mod_id=sfm\nmod_version=@@sfm.projection.mod_version@@\nminecraft_version={}\nneo_version={neo_version}\n",
            fixture.upstream,
        ))?;
        let loader_metadata = if matches!(target, "1.21.0" | "1.21.1" | "26.1.2") {
            "neoforge.mods.toml"
        } else {
            "mods.toml"
        };
        let loader_metadata = fixture
            .repository()
            .join(CORE_ROOT)
            .join("src/main/resources/META-INF")
            .join(loader_metadata);
        fs::create_dir_all(
            loader_metadata
                .parent()
                .ok_or_else(|| eyre::eyre!("fixture metadata path has no parent"))?,
        )?;
        fs::write(
            loader_metadata,
            b"modLoader=\"javafml\"\n[[mods]]\nmodId=\"${mod_id}\"\nversion=\"${mod_version}\"\n",
        )?;
        let changelog = fixture.repository().join(CORE_ROOT).join(CHANGELOG);
        fs::create_dir_all(
            changelog
                .parent()
                .ok_or_else(|| eyre::eyre!("fixture changelog path has no parent"))?,
        )?;
        fs::write(
            changelog,
            format!("{FRONT_MATTER}{SECTION}---- 4.34.0 ----\r\n-- Historical change.\r\n"),
        )?;
        let mut loaded = fixture.owned.load_catalog()?;
        loaded.feature_registry.insert_fixture_feature(
            BEHAVIOR.to_owned(),
            CoreFeatureDefinition {
                supported_targets: vec![target.to_owned()],
                requires: vec![],
            },
        );
        for key in [&fixture.key, &fixture.dev_key] {
            loaded
                .catalog
                .0
                .get_mut(key)
                .ok_or_else(|| eyre::eyre!("missing fixture projection {key}"))?
                .mod_version = ModVersion::parse("4.35.0")?;
        }
        fs::write(
            fixture.repository().join(CATALOG_PATH),
            loaded.to_document_json()?,
        )?;
        Ok(fixture)
    }

    #[must_use]
    pub fn repository(&self) -> &Path {
        self.owned.repository()
    }

    #[must_use]
    pub fn root(&self) -> PathBuf {
        self.repository()
            .join("platform/minecraft/projections")
            .join(&self.key)
    }

    /// # Errors
    /// Returns an error if the fixture Gradle properties cannot be written.
    pub fn set_properties(&mut self, bytes: &str) -> Result<()> {
        let bytes = test_content(bytes);
        self.owned.set_project_file_for(
            &self.target,
            "gradle.properties",
            "gradle.properties",
            bytes.as_bytes(),
            false,
        )
    }

    /// # Errors
    /// Returns an error if the fixture catalog or requested version cannot be updated.
    pub fn set_version(&self, key: &str, version: &str) -> Result<()> {
        let mut loaded = self.owned.load_catalog()?;
        let entry = loaded
            .catalog
            .0
            .get_mut(key)
            .ok_or_else(|| eyre::eyre!("missing fixture projection {key}"))?;
        entry.mod_version = ModVersion::parse(version)?;
        fs::write(
            self.repository().join(CATALOG_PATH),
            loaded.to_document_json()?,
        )?;
        Ok(())
    }

    /// Publish the fixture projection and check its output directory.
    ///
    /// # Panics
    /// Panics if publishing fails or writes a different projection directory.
    pub fn publish(&self) {
        let published = self.owned.publish(&self.key);
        assert!(fs::canonicalize(self.root()).is_ok_and(|root| root == published));
    }

    /// # Errors
    /// Returns an error if the release fixture request cannot be constructed.
    pub fn request(&self, key: &str) -> Result<CatalogReleaseRequest> {
        CatalogReleaseRequest::new(
            self.repository(),
            key.to_owned(),
            CatalogReleaseVersion::parse("4.35.0")?,
        )
    }

    /// # Errors
    /// Returns an error if the fixture does not satisfy release plan admission.
    pub fn prepare(&self) -> Result<CatalogReleasePlan> {
        CatalogReleasePlan::prepare(&self.request(&self.key)?, &CancellationToken::new())
    }

    /// # Errors
    /// Returns an error if the fixture inventory cannot be read.
    #[cfg(test)]
    pub(super) fn assert_rejected_without_writes(&self, diagnostic: &str) -> Result<()> {
        let before = inventory(self.repository())?;
        let error = self.prepare().unwrap_err().to_string();
        assert!(error.contains(diagnostic), "{error}");
        assert_eq!(inventory(self.repository())?, before);
        Ok(())
    }
}

// Include directories, so creating even an empty cache/build root is detected.
/// # Errors
/// Returns an error if a fixture file cannot be enumerated or read.
pub fn inventory(root: &Path) -> Result<BTreeMap<PathBuf, Option<Vec<u8>>>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|entry| {
            let entry = entry?;
            let relative = entry.path().strip_prefix(root)?.to_path_buf();
            let bytes = if entry.file_type().is_dir() {
                None
            } else {
                Some(fs::read(entry.path())?)
            };
            Ok((relative, bytes))
        })
        .collect()
}
