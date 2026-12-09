use crate::branch_targets::WorktreeTarget;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jdk;
use crate::paths::CacheHome;
use crate::prism::meta::PrismLoaderSelection;
use crate::prism::meta::resolve_loader_component;
use crate::prism::meta::resolve_lwjgl_component;
use crate::toolchain_lockfile_schema;
use eyre::Context;
use facet::Facet;
use sfm_core::gradle_inputs::java_toolchain_script_path;
use std::fs::read_to_string;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct PrismInstancePlan {
    pub branch: String,
    pub minecraft_version: String,
    pub loader: PrismLoaderComponent,
    pub java: PrismJavaPlan,
    pub lwjgl: Option<PrismComponent>,
}

#[derive(Clone, Debug)]
pub struct PrismLoaderReport {
    pub branch: String,
    pub minecraft_version: String,
    pub loader_uid: String,
    pub loader_name: String,
    pub pinned: String,
    pub recommended: Option<String>,
    pub latest: Option<String>,
    pub selected: String,
    pub java_major: u32,
    pub java_path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct PrismLoaderComponent {
    pub cached_name: String,
    pub uid: String,
    pub version: String,
    pub pinned_version: String,
    pub recommended_version: Option<String>,
    pub latest_version: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PrismJavaPlan {
    pub executable: PathBuf,
    pub home: Option<PathBuf>,
    pub major_version: u32,
    pub version_output: String,
}

#[derive(Clone, Debug)]
pub struct PrismComponent {
    pub cached_name: String,
    pub uid: String,
    pub version: String,
    pub dependency_only: bool,
}

#[derive(Debug, Facet)]
struct LastBuildPlan {
    branch_name: String,
    minecraft_version: String,
    java_release: u32,
    loader_toolchain: LastBuildLoaderToolchainPlan,
}

#[derive(Debug, Facet)]
struct LastBuildLoaderToolchainPlan {
    base_coordinate: String,
}

/// Build the Prism instance plan for a worktree from the last clean-slate build plan.
///
/// # Errors
///
/// Returns an error if the worktree has no build plan or Prism metadata cannot be resolved.
pub fn instance_plan_for_target(
    host: &MinecraftToolchainEnvironment,
    target: &WorktreeTarget,
    loader_selection: PrismLoaderSelection,
    java_home: Option<&Path>,
    cache_home: &CacheHome,
) -> eyre::Result<PrismInstancePlan> {
    let plan = read_last_build_plan(target.worktree_path.as_path())?;
    let loader = resolve_loader_component(
        &plan.minecraft_version,
        &plan.loader_toolchain.base_coordinate,
        loader_selection,
    )?;
    let lwjgl = resolve_lwjgl_component(&plan.minecraft_version)?;
    let runtime_java = jdk::resolve_exact_java_for_minecraft_dir(
        host,
        &target
            .worktree_path
            .as_path()
            .join("platform")
            .join("minecraft"),
        plan.java_release,
        java_home,
        cache_home,
    )?;
    Ok(PrismInstancePlan {
        branch: plan.branch_name,
        minecraft_version: plan.minecraft_version,
        loader,
        java: PrismJavaPlan {
            executable: runtime_java.executable,
            home: runtime_java.home,
            major_version: runtime_java.major_version,
            version_output: runtime_java.version_output,
        },
        lwjgl,
    })
}

/// Build the Prism instance plan for a catalog projection directly from its
/// toolchain lockfile and Java toolchain metadata.
///
/// # Errors
///
/// Returns an error if the projection lockfile, Java toolchain, or Prism metadata
/// cannot be read or resolved.
pub fn instance_plan_for_projection(
    host: &MinecraftToolchainEnvironment,
    projection_key: &str,
    project_root: &Path,
    minecraft_version: &str,
    loader_selection: PrismLoaderSelection,
    java_home: Option<&Path>,
    cache_home: &CacheHome,
) -> eyre::Result<PrismInstancePlan> {
    let inputs = read_projection_prism_inputs(project_root, minecraft_version)?;
    let loader = resolve_loader_component(
        minecraft_version,
        &inputs.loader_coordinate,
        loader_selection,
    )?;
    let lwjgl = resolve_lwjgl_component(minecraft_version)?;
    let runtime_java = jdk::resolve_exact_java_for_minecraft_dir(
        host,
        project_root,
        inputs.java_release,
        java_home,
        cache_home,
    )?;
    Ok(PrismInstancePlan {
        branch: projection_key.to_owned(),
        minecraft_version: minecraft_version.to_owned(),
        loader,
        java: PrismJavaPlan {
            executable: runtime_java.executable,
            home: runtime_java.home,
            major_version: runtime_java.major_version,
            version_output: runtime_java.version_output,
        },
        lwjgl,
    })
}

/// Resolve loader report rows for the selected worktree.
///
/// # Errors
///
/// Returns an error if build plans or Prism metadata cannot be read.
pub fn loader_report_for_target(
    host: &MinecraftToolchainEnvironment,
    target: &WorktreeTarget,
    loader_selection: PrismLoaderSelection,
    cache_home: &CacheHome,
) -> eyre::Result<PrismLoaderReport> {
    let plan = instance_plan_for_target(host, target, loader_selection, None, cache_home)?;
    Ok(loader_report_from_plan(plan))
}

/// Resolve loader report rows for a catalog projection.
///
/// # Errors
///
/// Returns an error if projection lockfile, Java toolchain, or Prism metadata cannot be read.
pub fn loader_report_for_projection(
    host: &MinecraftToolchainEnvironment,
    projection_key: &str,
    project_root: &Path,
    minecraft_version: &str,
    loader_selection: PrismLoaderSelection,
    cache_home: &CacheHome,
) -> eyre::Result<PrismLoaderReport> {
    let plan = instance_plan_for_projection(
        host,
        projection_key,
        project_root,
        minecraft_version,
        loader_selection,
        None,
        cache_home,
    )?;
    Ok(loader_report_from_plan(plan))
}

fn loader_report_from_plan(plan: PrismInstancePlan) -> PrismLoaderReport {
    PrismLoaderReport {
        branch: plan.branch,
        minecraft_version: plan.minecraft_version,
        loader_uid: plan.loader.uid,
        loader_name: plan.loader.cached_name,
        pinned: plan.loader.pinned_version,
        recommended: plan.loader.recommended_version,
        latest: plan.loader.latest_version,
        selected: plan.loader.version,
        java_major: plan.java.major_version,
        java_path: plan.java.executable,
    }
}

#[derive(Debug, Eq, PartialEq)]
struct ProjectionPrismInputs {
    loader_coordinate: String,
    java_release: u32,
}

fn read_projection_prism_inputs(
    project_root: &Path,
    minecraft_version: &str,
) -> eyre::Result<ProjectionPrismInputs> {
    let lockfile_path = project_root.join("sfm-toolchain.lock.json");
    let content = read_to_string(&lockfile_path).wrap_err_with(|| {
        format!(
            "Failed to read projection lockfile: {}",
            lockfile_path.display()
        )
    })?;
    let lockfile = toolchain_lockfile_schema::parse_document(&content)
        .wrap_err_with(|| {
            format!(
                "Failed to parse projection lockfile: {}",
                lockfile_path.display()
            )
        })?
        .into_v4();

    let loader_dependency_id = &lockfile.platform.loader_dependency;
    let loader_coordinate = lockfile
        .dependencies
        .iter()
        .find(|dependency| dependency.id == *loader_dependency_id)
        .and_then(|dependency| {
            dependency
                .components
                .iter()
                .find_map(|component| component.derived_checks.resolved_coordinate.clone())
        })
        .ok_or_else(|| {
            eyre::eyre!(
                "Projection lockfile {} is missing a resolved coordinate for loader dependency `{loader_dependency_id}`",
                lockfile_path.display()
            )
        })?;

    let java_release =
        read_projection_java_release(project_root, minecraft_version, &lockfile, &lockfile_path)?;

    Ok(ProjectionPrismInputs {
        loader_coordinate,
        java_release,
    })
}

fn read_projection_java_release(
    project_root: &Path,
    minecraft_version: &str,
    lockfile: &toolchain_lockfile_schema::version::v4::ArtifactLockfileV4,
    lockfile_path: &Path,
) -> eyre::Result<u32> {
    let script_path = java_toolchain_script_path(project_root, minecraft_version)?;
    if script_path.is_file() {
        let content = read_to_string(&script_path)
            .wrap_err_with(|| format!("Failed to read {}", script_path.display()))?;
        return parse_java_language_version(&content, &script_path);
    }

    if let Some(neoform) = &lockfile.neoform {
        return Ok(u32::from(neoform.compiler_release));
    }

    if let Some(major) = lockfile
        .jdk_pins
        .as_deref()
        .and_then(|pins| pins.iter().map(|pin| pin.major).min())
    {
        return Ok(major);
    }

    eyre::bail!(
        "Could not determine Java release for projection {}: neither {} nor lockfile Java metadata in {} specifies a Java release",
        project_root.display(),
        script_path.display(),
        lockfile_path.display()
    );
}

fn parse_java_language_version(content: &str, path: &Path) -> eyre::Result<u32> {
    let marker = "JavaLanguageVersion.of(";
    let start = content.find(marker).ok_or_else(|| {
        eyre::eyre!(
            "Could not find JavaLanguageVersion.of(...) in {}",
            path.display()
        )
    })? + marker.len();
    let end = content[start..]
        .find(')')
        .ok_or_else(|| eyre::eyre!("Could not parse Java toolchain in {}", path.display()))?
        + start;
    content[start..end]
        .trim()
        .parse()
        .wrap_err_with(|| format!("Could not parse Java release from {}", path.display()))
}

fn read_last_build_plan(worktree_path: &Path) -> eyre::Result<LastBuildPlan> {
    let plan_path = worktree_path
        .join("platform")
        .join("minecraft")
        .join("build")
        .join("sfm-toolchain")
        .join("state")
        .join("last-plan.json");
    let content = read_to_string(&plan_path)
        .wrap_err_with(|| format!("Failed to read build plan: {}", plan_path.display()))?;
    facet_json::from_str(&content)
        .wrap_err_with(|| format!("Failed to parse build plan: {}", plan_path.display()))
}

#[cfg(test)]
mod tests {
    use super::ProjectionPrismInputs;
    use super::read_projection_prism_inputs;
    use std::fs;
    use std::path::Path;

    fn write_lockfile(
        project_root: &Path,
        loader_id: &str,
        loader_coordinate: &str,
        neoform_section: &str,
        jdk_pins_section: &str,
    ) -> eyre::Result<()> {
        let hash = "blake3:0123456789abcdef0123456789abcdef01234567";
        let json = format!(
            concat!(
                r#"{{"schema_version":4,"platform":{{"minecraft_dependency":"minecraft","loader_dependency":"{loader_id}"}},"policy":{{"allow_local_artifact_cache":false}},{neoform_section}"repositories":[],{jdk_pins_section}"features":[],"profiles":[{{"id":"gradle","features":[]}},{{"id":"rust-toolchain","features":[]}}],"dependencies":["#,
                r#"{{"id":"minecraft","kind":"minecraft","role":"platform","display_name":null,"project_url":null,"notes":null,"components":[{{"id":"main","declaration":{{"acquisition":{{"toolchain":{{"kind":"minecraft","requested_version":"1.20.4"}}}},"scopes":["compile","runtime"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"version-test","resolved_coordinate":null,"expected_hash":"{hash}","cache_path":"$sfm-cache/minecraft/version.json"}},"source_providers":[]}}]}},"#,
                r#"{{"id":"{loader_id}","kind":"loader","role":"platform","display_name":null,"project_url":null,"notes":null,"components":[{{"id":"userdev","declaration":{{"acquisition":{{"toolchain":{{"kind":"loader","requested_version":"test"}}}},"scopes":["compile","runtime"],"artifact_treatment":"plain","data_run_policy":"include"}},"derived_checks":{{"artifact_id":"loader-test","resolved_coordinate":"{loader_coordinate}","expected_hash":"{hash}","cache_path":"$sfm-cache/maven/loader.jar"}},"source_providers":[]}}]}}"#,
                r#"],"artifacts":["#,
                r#"{{"id":"version-test","owner":{{"dependency_id":"minecraft","component_id":"main"}},"purposes":["toolchain"],"coordinate":null,"repository_id":null,"url":"https://example.invalid/version.json","hash":"{hash}","cache_path":"$sfm-cache/minecraft/version.json","provenance":"remote-http","source_git":null,"source_build":null,"weak":null}},"#,
                r#"{{"id":"loader-test","owner":{{"dependency_id":"{loader_id}","component_id":"userdev"}},"purposes":["toolchain"],"coordinate":"{loader_coordinate}","repository_id":null,"url":"https://example.invalid/loader.jar","hash":"{hash}","cache_path":"$sfm-cache/maven/loader.jar","provenance":"remote-maven","source_git":null,"source_build":null,"weak":null}}"#,
                r#"]}}"#,
            ),
            loader_id = loader_id,
            loader_coordinate = loader_coordinate,
            neoform_section = neoform_section,
            jdk_pins_section = jdk_pins_section,
            hash = hash,
        );
        fs::write(project_root.join("sfm-toolchain.lock.json"), json)?;
        Ok(())
    }

    #[test]
    fn reads_forge_projection_inputs_from_lockfile_and_java_toolchain() -> eyre::Result<()> {
        let project = tempfile::tempdir()?;
        fs::create_dir_all(project.path().join("gradle"))?;
        fs::write(
            project.path().join("gradle/java-toolchain.gradle"),
            "java.toolchain.languageVersion = JavaLanguageVersion.of(17)\n",
        )?;
        write_lockfile(
            project.path(),
            "forge",
            "net.minecraftforge:forge:1.19.2-43.4.0:userdev",
            "",
            "",
        )?;

        let inputs = read_projection_prism_inputs(project.path(), "1.19.2")?;
        assert_eq!(
            inputs,
            ProjectionPrismInputs {
                loader_coordinate: "net.minecraftforge:forge:1.19.2-43.4.0:userdev".to_owned(),
                java_release: 17,
            }
        );
        Ok(())
    }

    #[test]
    fn prefers_java_toolchain_and_falls_back_to_neoform_compiler_release() -> eyre::Result<()> {
        let project = tempfile::tempdir()?;
        let neoform_section = r#"
  "neoform": {
    "compiler_release": 17,
    "minimum_tool_jvm": 21,
    "parents": [{"coordinate":"net.neoforged:neoforge:20.4.231:userdev","original_content_hash":"blake3:0123456789abcdef0123456789abcdef01234567","bytes":1024,"sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","entry":"config.json","entry_sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}],
    "tools": ["net.neoforged:mergetool:2.0.2:fatjar"],
    "libraries": [],
    "function_classpaths": [{"node":"merge","coordinates":["net.neoforged:mergetool:2.0.2:fatjar"]}],
    "artifacts": [{"coordinate":"net.neoforged:mergetool:2.0.2:fatjar","url":"https://maven.neoforged.net/releases/net/neoforged/mergetool/2.0.2/mergetool-2.0.2-fatjar.jar","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","bytes":1024}]
  },"#;
        let jdk_pins_section = r#"
  "jdk_pins": [
    {"major": 17, "vendor": "JetBrains", "version": "17.0.14", "build": "b1367.22", "flavor": "jbrsdk", "artifacts": [{"platform": "windows-x64", "url": "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip", "sha512": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}]},
    {"major": 21, "vendor": "JetBrains", "version": "21.0.11", "build": "b1163.116", "flavor": "jbrsdk", "artifacts": [{"platform": "windows-x64", "url": "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-21.0.11-windows-x64-b1163.116.zip", "sha512": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}]}
  ],"#;
        write_lockfile(
            project.path(),
            "neoforge",
            "net.neoforged:neoforge:20.4.231:userdev",
            neoform_section,
            jdk_pins_section,
        )?;

        let inputs = read_projection_prism_inputs(project.path(), "1.20.4")?;
        assert_eq!(
            inputs,
            ProjectionPrismInputs {
                loader_coordinate: "net.neoforged:neoforge:20.4.231:userdev".to_owned(),
                java_release: 17,
            }
        );

        fs::create_dir_all(project.path().join("gradle"))?;
        fs::write(
            project.path().join("gradle/java-toolchain.gradle"),
            "java.toolchain.languageVersion = JavaLanguageVersion.of(25)\n",
        )?;
        let overridden = read_projection_prism_inputs(project.path(), "26.1.2")?;
        assert_eq!(overridden.java_release, 25);
        Ok(())
    }
}
