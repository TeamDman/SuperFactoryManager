use std::path::Path;
use std::path::PathBuf;

/// Old branch projects keep their Gradle inputs in Minecraft-version directories.
fn project_or_branch_file(project_file: PathBuf, branch_file: PathBuf) -> eyre::Result<PathBuf> {
    if project_file.try_exists()? || !branch_file.try_exists()? {
        Ok(project_file)
    } else {
        Ok(branch_file)
    }
}

///
/// # Errors
/// Returns an error if the toolchain script cannot be resolved.
pub fn java_toolchain_script_path(
    minecraft_dir: &Path,
    minecraft_version: &str,
) -> eyre::Result<PathBuf> {
    let gradle = minecraft_dir.join("gradle");
    let filename = "java-toolchain.gradle";
    project_or_branch_file(
        gradle.join(filename),
        gradle
            .join("java-toolchain")
            .join(minecraft_version)
            .join(filename),
    )
}

///
/// # Errors
/// Returns an error if the source-exclude list cannot be resolved.
pub fn source_exclude_list_path(
    minecraft_dir: &Path,
    minecraft_version: &str,
    source_set: &str,
) -> eyre::Result<PathBuf> {
    let dir = minecraft_dir.join("gradle/source-excludes");
    let filename = format!("{source_set}-java.txt");
    project_or_branch_file(
        dir.join(&filename),
        dir.join(minecraft_version).join(&filename),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn flat_project_inputs_take_precedence_over_leftover_branch_files() -> eyre::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let toolchain = root.join("gradle/java-toolchain.gradle");
        let exclusions = root.join("gradle/source-excludes/main-java.txt");
        let branch_toolchain = root.join("gradle/java-toolchain/1.21/java-toolchain.gradle");
        let branch_exclusions = root.join("gradle/source-excludes/1.21/main-java.txt");
        fs::create_dir_all(root.join("gradle/java-toolchain/1.21"))?;
        fs::create_dir_all(root.join("gradle/source-excludes/1.21"))?;
        fs::write(&branch_toolchain, "old")?;
        fs::write(&branch_exclusions, "old")?;
        assert_eq!(java_toolchain_script_path(root, "1.21")?, branch_toolchain);
        assert_eq!(
            source_exclude_list_path(root, "1.21", "main")?,
            branch_exclusions
        );

        fs::write(&toolchain, "current")?;
        fs::write(&exclusions, "")?;
        assert_eq!(java_toolchain_script_path(root, "1.21")?, toolchain);
        assert_eq!(source_exclude_list_path(root, "1.21", "main")?, exclusions);
        Ok(())
    }
}
