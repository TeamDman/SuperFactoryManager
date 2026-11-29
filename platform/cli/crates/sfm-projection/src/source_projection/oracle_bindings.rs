use super::core_catalog::CoreCatalog;
use super::oracle_binding::OracleBinding;
use super::oracle_compare::ComparisonPolicy;
use super::projection_definition::ProjectionDefinition;
use super::provenance::sha256;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

const BINDINGS_SCHEMA: &str = "sfm:projection_oracles@1";
const SCOPE: &str = "sfm:minecraft_project_inputs@1";
const PREFIX: &str = "platform/minecraft";

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct OracleBindings {
    pub schema: String,
    pub scope: String,
    pub comparison_policy: ComparisonPolicy,
    pub bindings: Vec<OracleBinding>,
}

/// Historical Git evidence attached to one named projection.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ProjectionOracle {
    pub reference: String,
    pub commit: String,
    pub tree: String,
    pub source_prefix: String,
    pub expected_files: usize,
    pub inventory_identity: String,
}

/// The exact published release tag commits, independently checked when read.
/// The `1.21.0` target deliberately has a `1.21.0` tag even though its Gradle
/// `minecraft_version` property is `1.21`.
const RELEASE_4_34_0_TAGS: [(&str, &str, &str); 10] = [
    (
        "1.19.2",
        "4.34.0-1.19.2",
        "31135b8e86801b862d5cb2283c7c5878b7cc5bb4",
    ),
    (
        "1.19.4",
        "4.34.0-1.19.4",
        "23785b63e3e1fe35e5be6a6d89b6638ee0ff0daa",
    ),
    (
        "1.20",
        "4.34.0-1.20",
        "3df18123a19535fd0e5d1dc81aa302105c3fd2f6",
    ),
    (
        "1.20.1",
        "4.34.0-1.20.1",
        "bb5babf12f467235b3a44ad5098666ee3ed171ec",
    ),
    (
        "1.20.2",
        "4.34.0-1.20.2",
        "cfbbafaeda4a006ae32743a92de330711983056b",
    ),
    (
        "1.20.3",
        "4.34.0-1.20.3",
        "1b7f9605da0ef13c7601daf3786545868dfc3c78",
    ),
    (
        "1.20.4",
        "4.34.0-1.20.4",
        "a637581b5e1078d7cc0ca68333add568e3e387ff",
    ),
    (
        "1.21.0",
        "4.34.0-1.21.0",
        "6bfab8a21e7a5bbeb0bb136bf4e5b26f6ce03e25",
    ),
    (
        "1.21.1",
        "4.34.0-1.21.1",
        "f5366c79c823ff52712130e69dd9c8166c70bd14",
    ),
    (
        "26.1.2",
        "4.34.0-26.1.2",
        "fe32b29453b13b4f3050ad441677c7eb79e80814",
    ),
];

impl ProjectionOracle {
    pub(super) fn validate(&self, key: &str, entry: &ProjectionDefinition) -> Result<()> {
        for oid in [&self.commit, &self.tree] {
            ensure!(
                oid.len() == 40 && oid.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "Invalid oracle object ID for {key}"
            );
        }
        ensure!(
            self.source_prefix == PREFIX,
            "Unsupported oracle source prefix for {key}"
        );
        ensure!(
            self.reference.starts_with("refs/") && !self.reference.contains(['\n', '\r']),
            "Invalid oracle reference for {key}"
        );
        ensure!(
            self.expected_files > 0
                && self
                    .inventory_identity
                    .strip_prefix("sha256:")
                    .is_some_and(|digest| digest.len() == 64
                        && digest.bytes().all(|b| b.is_ascii_hexdigit())),
            "Invalid oracle inventory for {key}"
        );
        let target = entry.target_id()?;
        if let Some(published_target) = key.strip_prefix("sfm-4.34.0/mc-") {
            let (_, _, reviewed) = RELEASE_4_34_0_TAGS
                .iter()
                .find(|(id, _, _)| *id == target)
                .ok_or_else(|| eyre::eyre!("Missing reviewed release target {target}"))?;
            ensure!(
                target == published_target
                    && entry.environment.as_str() == "release"
                    && self.reference == format!("refs/tags/4.34.0-{target}")
                    && self.commit == *reviewed,
                "Published release pin cannot change"
            );
        } else if let Some(development_target) = key.strip_prefix("sfm-dev/mc-") {
            ensure!(
                target == development_target
                    && entry.environment.as_str() == "dev"
                    && self.reference == format!("refs/heads/{target}"),
                "Invalid development oracle for {key}"
            );
        }
        Ok(())
    }
}

impl OracleBindings {
    ///
    /// # Errors
    /// Fails if the catalog's oracle bindings are missing or invalid.
    pub fn from_catalog(catalog: &CoreCatalog) -> Result<Self> {
        let mut bindings = Vec::new();
        for (projection, entry) in &catalog.catalog.0 {
            if let Some(oracle) = &entry.oracle {
                bindings.push(OracleBinding {
                    projection: projection.clone(),
                    target_id: entry.target_id()?.to_owned(),
                    environment: entry.environment.as_str().to_owned(),
                    reference: oracle.reference.clone(),
                    commit: oracle.commit.clone(),
                    tree: oracle.tree.clone(),
                    source_prefix: oracle.source_prefix.clone(),
                    expected_files: oracle.expected_files,
                    inventory_identity: oracle.inventory_identity.clone(),
                });
            }
        }
        Ok(Self {
            schema: BINDINGS_SCHEMA.into(),
            scope: SCOPE.into(),
            comparison_policy: catalog.comparison_policy.clone(),
            bindings,
        })
    }

    ///
    /// # Errors
    /// Fails if the bindings cannot be serialized for hashing.
    pub fn identity(&self) -> Result<String> {
        Ok(sha256(facet_json::to_string(self)?.as_bytes()))
    }
}
