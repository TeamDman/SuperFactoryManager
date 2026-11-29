use super::super::guest_io::json;
use super::super::guest_io::read;
use crate::source_projection::native_project_target::development_native_loader;
use crate::source_projection::projection_definition::ProjectionDefinition;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::projections_document::ProjectionCatalogV1;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::str::from_utf8;

pub(super) const CATALOG: &str = "platform/minecraft/projections.json";
pub(super) const TEMPLATE: &str = "platform/minecraft/core-liquid-template";
pub(super) const CONFIGURATION: &str = "platform/minecraft/build-configuration";

#[derive(Facet)]
pub(super) struct Platform {
    pub java_major: u16,
    kind: String,
}
#[derive(Facet)]
pub(super) struct TargetRecipe {
    pub target: String,
    minecraft_version: String,
    pub platform: Platform,
}
#[derive(Facet)]
pub(super) struct CatalogListing {
    schema: String,
    projections: Vec<CatalogRow>,
}
#[derive(Facet)]
struct CatalogRow {
    projection: String,
    #[facet(flatten)]
    definition: ProjectionDefinition,
    target: String,
    java_major: u16,
    loader: String,
    linux_native_adapter: bool,
    dependency_snapshot: Value,
    runtime_validated: bool,
}

pub(super) struct Catalog {
    pub document: ProjectionCatalogV1,
    targets: BTreeMap<String, TargetRecipe>,
    pub readiness: BTreeMap<String, Value>,
}

fn target_java_major(target: &str) -> u16 {
    match target {
        "1.21.0" | "1.21.1" => 21,
        "26.1.2" => 25,
        _ => 17,
    }
}

fn target_platform_kind(target: &str) -> &'static str {
    match target {
        "1.19.2" | "1.19.4" | "1.20" => "forge_gradle_forge",
        "1.20.1" => "forge_gradle_neoforge_group",
        _ => "neogradle_userdev",
    }
}

impl Catalog {
    pub fn load(source: &Path) -> Result<Self> {
        let bytes = read(&source.join(CATALOG), 4 * 1024 * 1024)?;
        let (document, _) = ProjectionCatalogV1::parse(from_utf8(&bytes)?)?;
        let targets = SUPPORTED_TARGETS
            .iter()
            .map(|(target, minecraft)| {
                (
                    (*minecraft).to_owned(),
                    TargetRecipe {
                        target: (*target).to_owned(),
                        minecraft_version: (*minecraft).to_owned(),
                        platform: Platform {
                            java_major: target_java_major(target),
                            kind: target_platform_kind(target).to_owned(),
                        },
                    },
                )
            })
            .collect();
        let path = source.join("support-readiness.json");
        let mut readiness = BTreeMap::new();
        if path.try_exists()? {
            for row in json::<Vec<Value>>(&path, 32 * 1024 * 1024)? {
                let key = row
                    .as_object()
                    .and_then(|obj| obj.get("projection"))
                    .and_then(Value::as_string)
                    .ok_or_else(|| eyre!("readiness row has no projection"))?
                    .as_str()
                    .to_owned();
                ensure!(
                    readiness.insert(key, row).is_none(),
                    "duplicate support readiness row"
                );
            }
        }
        Ok(Self {
            document,
            targets,
            readiness,
        })
    }
    pub fn target(&self, def: &ProjectionDefinition) -> Result<&TargetRecipe> {
        let target = self
            .targets
            .get(&def.minecraft_version)
            .ok_or_else(|| eyre!("missing build target for {}", def.minecraft_version))?;
        ensure!(
            target.target == def.target_id()?,
            "projection/recipe target mismatch"
        );
        Ok(target)
    }
    pub fn list(&self) -> Result<CatalogListing> {
        let missing: Value = facet_json::from_str(
            r#"{"cache_ready":false,"missing":["catalog cache snapshot not provided"]}"#,
        )?;
        let mut projections = Vec::new();
        for (key, definition) in &self.document.projections.0 {
            let target = self.target(definition)?;
            let platform = &target.platform;
            projections.push(CatalogRow {
                projection: key.clone(),
                definition: definition.clone(),
                target: target.target.clone(),
                java_major: platform.java_major,
                loader: if platform.kind == "forge_gradle_forge" {
                    "forge"
                } else {
                    "neoforge"
                }
                .into(),
                linux_native_adapter: development_native_loader(
                    &target.target,
                    &definition.minecraft_version,
                )
                .is_ok(),
                dependency_snapshot: self.readiness.get(key).unwrap_or(&missing).clone(),
                runtime_validated: false,
            });
        }
        Ok(CatalogListing {
            schema: "sfm:agent_catalog@1".into(),
            projections,
        })
    }
}
