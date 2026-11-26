use super::PreparedSource;
use super::core_catalog::CoreCatalog;
use super::core_inputs::CORE_ROOT;
use super::inputs::render_java_artifact_with;
use super::sync::ProjectedArtifact;
use crate::cancellation::CancellationToken;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use rayon::prelude::*;
use std::fs;
use std::path::Path;

pub(crate) const SCHEDULER: &str = "src/gametest/java/ca/teamdman/sfm/gametest/tests/compat/justdirethings/Issue610VisualControls.java";
const ENERGY: &str = "src/main/java/ca/teamdman/sfml/ast/OutputStatement.java";
const FIXTURE: &str = "src/gametest/java/ca/teamdman/sfm/gametest/tests/regression/Issue610PortableControlsGameTest.java";
const PROVIDER: &str =
    "src/main/java/ca/teamdman/sfm/common/capability/Issue610FixtureEnergyProvider.java";
const REGISTRY: &str = "src/main/java/ca/teamdman/sfm/common/registry/registration/SFMGlobalBlockCapabilityProviders.java";
const RELAY: &str =
    "src/main/java/ca/teamdman/sfm/common/capability/TunnelledBlockCapabilityRelay.java";

struct JavaWitness {
    path: &'static str,
    source: Vec<u8>,
    template: PreparedSource,
}

impl JavaWitness {
    fn read(core: &Path, path: &'static str) -> Result<Self> {
        let source = fs::read(core.join(path)).wrap_err_with(|| format!("reading {path}"))?;
        let text = std::str::from_utf8(&source)?.trim_start_matches('\u{feff}');
        let template = PreparedSource::parse(text)?;
        Ok(Self {
            path,
            source,
            template,
        })
    }

    fn check(&self, project: &Path, catalog: &CoreCatalog, key: &str) -> Result<()> {
        let bindings = catalog.context(key)?.bindings()?;
        let mut expected = ProjectedArtifact {
            related_references: None,
            source_path: self.path.to_owned(),
            output_bytes: Vec::new(),
            source_bytes: self.source.clone(),
            overlay: None,
        };
        render_java_artifact_with(self.path, &mut expected, |_| {
            self.template.render(&bindings)
        })?;
        ensure!(
            fs::read(project.join(self.path))? == expected.output_bytes,
            "{} differs from its {key} render",
            self.path
        );
        Ok(())
    }
}

#[tracing::instrument(level = "info", skip_all, name = "check_issue610_projections")]
pub(crate) fn check(catalog: &CoreCatalog, token: &CancellationToken) -> Result<Vec<String>> {
    let core = catalog.repo_root.join(CORE_ROOT);
    let energy = JavaWitness::read(&core, ENERGY)?;
    let scheduler = JavaWitness::read(&core, SCHEDULER)?;
    let keys = catalog
        .catalog
        .matching_glob_names("sfm-*-issue610-portable/*")?;
    ensure!(
        keys.len() == 20,
        "expected both portable release lines across ten targets, found {}",
        keys.len()
    );
    keys.par_iter().try_for_each(|key| -> Result<()> {
        token.bail_if_cancelled()?;
        let check_projection = || -> Result<()> {
            let (release, target) = key
                .split_once("-issue610-portable/")
                .ok_or_else(|| eyre::eyre!("invalid portable projection key"))?;
            let project = catalog.repo_root.join(catalog.catalog.project_dir(key)?);
            energy.check(&project, catalog, &format!("{release}/{target}"))?;
            scheduler.check(&project, catalog, key)?;
            let fixed = release == "sfm-4.35.0";
            ensure!(
                fixed || release == "sfm-4.34.0",
                "unexpected portable release {release}"
            );
            let fixture = fs::read_to_string(project.join(FIXTURE))?;
            ensure!(
                fixture.contains(&format!("EXPECT_FIXED = {fixed}"))
                    && [
                        "RUN MANAGER",
                        "DRAIN SECOND",
                        "MANUAL MODE",
                        "Not Mekanism/JDT"
                    ]
                    .iter()
                    .all(|part| fixture.contains(part)),
                "fixture expectations differ"
            );
            ensure!(
                fs::read_to_string(project.join(REGISTRY))?
                    .contains("ISSUE_610_FIXTURE = REGISTERER.register"),
                "fixture registration missing"
            );
            let modern = matches!(
                target,
                "mc-1.20.3" | "mc-1.20.4" | "mc-1.21.0" | "mc-1.21.1" | "mc-26.1.2"
            );
            ensure!(
                project.join(RELAY).try_exists()? == (fixed && modern),
                "unexpected capability relay membership"
            );
            let adapter = fs::read_to_string(project.join(PROVIDER))?;
            let valid = match target {
                "mc-26.1.2" => {
                    adapter.contains("SimpleEnergyHandler")
                        && adapter.contains("TransactionContext")
                        && !adapter.contains("EnergyStorage")
                }
                "mc-1.19.2" | "mc-1.19.4" | "mc-1.20" | "mc-1.20.1" => {
                    adapter.contains("net.minecraftforge.energy.EnergyStorage")
                        && !adapter.contains("TransactionContext")
                }
                _ => {
                    adapter.contains("net.neoforged.neoforge.energy.EnergyStorage")
                        && !adapter.contains("TransactionContext")
                }
            };
            ensure!(valid, "fixture uses the wrong energy API");
            Ok(())
        };
        check_projection().wrap_err_with(|| format!("checking {key}"))
    })?;
    Ok(keys)
}
