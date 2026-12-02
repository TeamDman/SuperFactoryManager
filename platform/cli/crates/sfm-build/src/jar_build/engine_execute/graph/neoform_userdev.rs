use super::cache_state::reset_cache_directory;
use crate::jar_build::ArtifactId;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use tracing::info;
use tracing::instrument;

#[expect(
    clippy::too_many_lines,
    reason = "NeoForm userdev orchestration keeps cache checks, arguments, and state writes visible."
)]
#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
pub(in crate::jar_build::engine) fn execute_neoform_userdev(
    context: &ExecutionContext<'_>,
) -> eyre::Result<()> {
    let neoform_root = context
        .plan
        .cache_dir
        .join("neoform")
        .join(context.plan.minecraft_version.as_str());
    let output_root = neoform_root.join("classes");
    let nfrt_home = neoform_root.join("nfrt-home");
    let nfrt_work = neoform_root.join("nfrt-work");
    let artifact_manifest = neoform_root.join("artifact-manifest.properties");
    let problem_report = neoform_root.join("problems.json");
    let game_jar = neoform_dev_compile_jar(context);
    let game_sources = output_root.join("gameSourcesWithNeoForge.jar");

    if context.plan.refresh {
        info!(target: ENGINE_TRACE_TARGET, "neoform_userdev refresh requested");
        reset_cache_directory(&context.plan.cache_dir, &neoform_root)?;
    }
    fs::create_dir_all(&output_root)?;
    fs::create_dir_all(&nfrt_home)?;
    fs::create_dir_all(&nfrt_work)?;
    write_neoform_artifact_manifest(context, &artifact_manifest)?;

    if game_jar.is_file() && game_sources.is_file() && !context.plan.refresh {
        info!(target: ENGINE_TRACE_TARGET,
            output = %game_jar.display(),
            "neoform_userdev cache hit"
        );
        context.write_node_state(
            "execute-neoform-userdev",
            &["NeoForge userdev", "NeoForm Runtime"],
            &[game_jar.clone(), game_sources.clone()],
            "complete",
        )?;
        return Ok(());
    }
    info!(target: ENGINE_TRACE_TARGET,
        output = %game_jar.display(),
        refresh = context.plan.refresh,
        "neoform_userdev cache miss"
    );

    let mut args = vec![
        "--home-dir".to_string(),
        nfrt_home.display().to_string(),
        "--work-dir".to_string(),
        nfrt_work.display().to_string(),
        "--artifact-manifest".to_string(),
        artifact_manifest.display().to_string(),
        "--warn-on-artifact-manifest-miss".to_string(),
        "--no-color".to_string(),
        "--no-emojis".to_string(),
    ];
    for repository in &context.plan.repositories {
        args.push(format!("--add-repository={}", repository.url));
    }
    args.extend([
        "run".to_string(),
        "--dist".to_string(),
        "joined".to_string(),
        "--neoforge".to_string(),
        context.plan.loader_toolchain.userdev_coordinate.clone(),
        "--write-result".to_string(),
        format!("gameJarWithNeoForge:{}", game_jar.display()),
        "--write-result".to_string(),
        format!("gameSourcesWithNeoForge:{}", game_sources.display()),
        "--problems-report".to_string(),
        problem_report.display().to_string(),
    ]);

    if let Some(java_home) = &context.plan.java.home {
        args.extend(["--java-home".to_string(), java_home.display().to_string()]);
    }

    if let Some(parchment) = context.maybe_artifact(ArtifactId::from("parchment-data"))
        && let Some(coordinate) = &parchment.coordinate
    {
        args.extend([
            "--parchment-data".to_string(),
            coordinate.clone(),
            "--parchment-conflict-prefix".to_string(),
            "p_".to_string(),
        ]);
    }

    let project_at = context
        .plan
        .minecraft_dir
        .join("src")
        .join("main")
        .join("resources")
        .join("META-INF")
        .join("accesstransformer.cfg");
    if project_at.is_file() {
        context.assert_allowed_input(&project_at)?;
        args.extend([
            "--access-transformer".to_string(),
            project_at.display().to_string(),
        ]);
    }

    context.run_java_tool("tool-neoform-runtime", &[], &args, &neoform_root)?;
    if !game_jar.is_file() {
        eyre::bail!(
            "NeoForm Runtime completed without producing {}",
            game_jar.display()
        );
    }

    context.write_node_state(
        "execute-neoform-userdev",
        &["NeoForge userdev", "NeoForm Runtime"],
        &[game_jar, game_sources],
        "complete",
    )
}

pub(super) fn neoform_dev_compile_jar(context: &ExecutionContext<'_>) -> PathBuf {
    context
        .plan
        .cache_dir
        .join("neoform")
        .join(context.plan.minecraft_version.as_str())
        .join("classes")
        .join("gameJarWithNeoForge.jar")
}

pub(in crate::jar_build::engine) fn required_minecraft_mapping_url<'a>(
    context: &ExecutionContext<'_>,
    url: Option<&'a str>,
    side: &str,
) -> eyre::Result<&'a str> {
    url.ok_or_else(|| {
        eyre::eyre!(
            "Minecraft {} version metadata does not include {side} mappings; this is only supported by the NeoGradle/NeoForm executor.",
            context.plan.minecraft_version
        )
    })
}

fn write_neoform_artifact_manifest(
    context: &ExecutionContext<'_>,
    output: &Path,
) -> eyre::Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut lines = Vec::new();
    for artifact in &context.plan.artifacts {
        let Some(coordinate) = &artifact.coordinate else {
            continue;
        };
        context.assert_allowed_input(&artifact.cache_path)?;
        lines.push(format!(
            "{}={}",
            java_properties_escape(coordinate),
            java_properties_escape(&artifact.cache_path.display().to_string())
        ));
    }
    lines.sort();
    lines.dedup();
    fs::write(output, lines.join("\n"))
        .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    Ok(())
}

fn java_properties_escape(input: &str) -> String {
    let mut output = String::new();
    for character in input.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            ':' => output.push_str("\\:"),
            '=' => output.push_str("\\="),
            ' ' => output.push_str("\\ "),
            _ => output.push(character),
        }
    }
    output
}
