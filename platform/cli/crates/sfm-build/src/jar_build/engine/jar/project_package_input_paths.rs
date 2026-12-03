use std::path::Path;
use std::path::PathBuf;

// Shared lexical spelling only; named owner, path and argv admission remain separate.
pub(in crate::jar_build::engine) struct ProjectPackageInputPaths {
    pub(in crate::jar_build::engine) development_jar: PathBuf,
    pub(in crate::jar_build::engine) reobf_mapping: PathBuf,
    pub(in crate::jar_build::engine) mixin_reobf_mapping: PathBuf,
}

pub(in crate::jar_build::engine) fn project_package_input_paths(
    cache_dir: &Path,
    minecraft_version: &str,
) -> ProjectPackageInputPaths {
    let project = cache_dir.join("project");
    ProjectPackageInputPaths {
        development_jar: project.join("dev.jar"),
        reobf_mapping: cache_dir
            .join("forge")
            .join(minecraft_version)
            .join("mappings")
            .join("official_to_srg.tsrg"),
        mixin_reobf_mapping: project.join("compileJava-mappings.tsrg"),
    }
}
