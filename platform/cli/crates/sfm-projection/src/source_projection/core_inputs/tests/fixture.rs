use super::super::build_target_metadata::BuildTargetMetadata;
use super::super::build_target_metadata::expected_build_target;
use super::super::collect_core_artifacts::prepare_core_artifacts;
use super::super::core_project_inputs::CoreProjectInputs;
use super::super::core_source_root::CORE_ROOT;
use super::super::validate_collected_project::REQUIRED_PROJECT_FILES;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use crate::source_projection::sync::ProjectedArtifact;
use eyre::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub(super) fn registry() -> SfmProjectionFeatureRegistry {
    SfmProjectionFeatureRegistry::test_registry(["alpha", "beta"])
}

pub(in crate::source_projection) fn context(version: &str, alpha: bool) -> ProjectionContext {
    let target = SUPPORTED_TARGETS
        .iter()
        .find(|(_, minecraft)| *minecraft == version)
        .unwrap()
        .0;
    let (loader, _) = expected_build_target(target);
    let mut targets = SUPPORTED_TARGETS
        .iter()
        .map(|(id, _)| (format!("mc_{}", id.replace('.', "_")), *id == target))
        .collect::<BTreeMap<_, _>>();
    targets.insert("forge".to_owned(), loader == "forge");
    targets.insert("neoforge".to_owned(), loader == "neoforge");
    ProjectionContext {
        mod_version: Some("4.34.0".to_owned()),
        minecraft_version: version.to_owned(),
        preset: "arbitrary/nested/key".to_owned(),
        environment: "dev".to_owned(),
        projection_key: "arbitrary/nested/key".to_owned(),
        features: BTreeMap::from([("alpha".to_owned(), alpha), ("beta".to_owned(), false)]),
        targets,
    }
}

pub(super) fn metadata() -> CoreProjectInputs {
    CoreProjectInputs {
        targets: SUPPORTED_TARGETS
            .iter()
            .map(|(id, _)| {
                let (loader, java_major) = expected_build_target(id);
                (
                    (*id).to_owned(),
                    BuildTargetMetadata {
                        java_major,
                        loader: loader.to_owned(),
                    },
                )
            })
            .collect(),
    }
}

pub(in crate::source_projection) struct Fixture {
    _temp: tempfile::TempDir,
    pub(in crate::source_projection) core: PathBuf,
    pub(in crate::source_projection) metadata: CoreProjectInputs,
}

impl Fixture {
    pub(in crate::source_projection) fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let core = temp.path().join(CORE_ROOT);
        fs::create_dir_all(core.join("src/main/java")).unwrap();
        fs::write(core.join("src/main/java/Shared.java"), b"class Shared {}\n").unwrap();
        let fixture = Self {
            _temp: temp,
            core,
            metadata: metadata(),
        };
        for output in REQUIRED_PROJECT_FILES {
            let bytes: &[u8] = match *output {
                "gradle.properties" => b"minecraft_version=1.19.2\nmod_version=4.34.0\n",
                "settings.gradle" => b"rootProject.name = 'sfm-1.19.2'\n",
                "gradle/wrapper/gradle-wrapper.properties" => {
                    b"distributionUrl=https\\://example.invalid/gradle-7.5-bin.zip\n"
                }
                "gradle/wrapper/gradle-wrapper.jar" => b"\0\xff\x01wrapper",
                _ => b"fixture\n",
            };
            fixture.write(output, bytes);
        }
        fixture
    }

    pub(in crate::source_projection) fn write(&self, input: &str, bytes: &[u8]) {
        let path = self.core.join(input);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    pub(in crate::source_projection) fn prepare(
        &self,
        context: &ProjectionContext,
    ) -> Result<BTreeMap<String, ProjectedArtifact>> {
        prepare_core_artifacts(&self.core, &self.metadata, context, &registry())
    }
}
