use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::checked_path::validate_relative_path;
use crate::source_projection::core_catalog::read_bounded_input;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

mod launch;
mod pack;
pub use launch::LaunchRequest;
pub use launch::launch;
pub use pack::pack;

const CONTROL: &str = "/opt/sfm/cargo/bin/sfm";
pub(super) const ENTRYPOINT: [&str; 3] = [CONTROL, "container", "launch-runtime"];
const JDK: &str = "/usr/lib/jvm/java-17-openjdk-amd64";

#[derive(Debug, Facet)]
struct RuntimeFile {
    bytes: u64,
    sha256: String,
}

#[derive(Debug, Facet)]
struct RuntimeManifest {
    schema: String,
    projection: String,
    argfile: String,
    game_directory: String,
    files: BTreeMap<String, RuntimeFile>,
    bytes: u64,
    compilation_at_launch: bool,
    launch_environment: BTreeMap<String, String>,
}

fn project_dir(work: &Path, projection: &str) -> Result<PathBuf> {
    validate_relative_path(projection)?;
    ensure!(
        projection.split('/').count() == 2,
        "expected a named Minecraft projection"
    );
    Ok(work.join("platform/minecraft/projections").join(projection))
}

fn validate_environment(environment: &BTreeMap<String, String>) -> Result<()> {
    ensure!(
        environment.iter().all(|(key, value)| matches!(
            key.as_str(),
            "MCP_MAPPINGS" | "MOD_CLASSES"
        ) && value.len() <= 1024 * 1024
            && !value.contains('\0')),
        "unexpected Java launch environment"
    );
    Ok(())
}

impl RuntimeManifest {
    fn load(work: &Path, projection: &str) -> Result<Self> {
        let work = checked_directory(work)?;
        let bytes = read_bounded_input(&work, "runtime-manifest.json", 64 * 1024 * 1024)?;
        let manifest: Self = facet_json::from_slice(&bytes)?;
        let project = project_dir(&work, projection)?;
        ensure!(
            manifest.schema == "sfm:prebuilt_runtime@1"
                && !manifest.compilation_at_launch
                && manifest.projection == projection
                && Path::new(&manifest.game_directory) == project.join("runGameTestPreview"),
            "runtime manifest does not match selected projection"
        );
        let arg = Path::new(&manifest.argfile);
        ensure!(
            arg.starts_with(project.join("build/sfm-runtime/slots"))
                && arg
                    .file_name()
                    .is_some_and(|name| name == "launch.java.args"),
            "unexpected Java argument file"
        );
        checked_file(
            &work,
            arg.strip_prefix(&work)?
                .to_str()
                .ok_or_else(|| eyre::eyre!("non-Unicode argument file"))?,
        )?;
        validate_environment(&manifest.launch_environment)?;
        Ok(manifest)
    }
}
