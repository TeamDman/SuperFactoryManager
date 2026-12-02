use super::compile_classpath::resolve_coordinates_for_classpath;
use super::javac_arguments::join_classpath;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::apply_java4shell_mitigation_to_command;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_execute::cache_state_matches;
use crate::jar_build::engine::engine_execute::input_fingerprint;
use crate::jar_build::engine::engine_execute::reset_cache_directory;
use crate::jar_build::engine::engine_execute::write_cache_state;
use crate::jar_build::engine::engine_plan::antlr_tool_version;
use crate::jar_build::engine::engine_run::CancellableOutput;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::run_command_capture_output;
use crate::jar_build::engine::engine_run::trace_subprocess_bytes;
use crate::jar_build::engine::resolve::Resolver;
use crate::jar_build::engine::select_project_compile_grammars;
use crate::jar_build::engine::verified_java_cache_matches;
use crate::jar_build::engine::write_project_java_cache;
use crate::jar_build::java_trust::JavaTrust;
use eyre::Context;
use eyre::Result;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

pub(in crate::jar_build::engine) fn resolve_antlr_classpath(
    context: &ExecutionContext<'_>,
    resolver: &Resolver,
) -> Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let dependencies = context.plan.parsed_dependencies()?;
    context.bail_if_cancelled()?;
    let coordinates = antlr_classpath_coordinates(antlr_tool_version(&dependencies))?;
    let coordinate_refs = coordinates.iter().map(String::as_str).collect::<Vec<_>>();
    resolve_coordinates_for_classpath(
        context,
        resolver,
        &coordinate_refs,
        ArtifactPurpose::from("ANTLR grammar generation"),
    )
}

pub(in crate::jar_build::engine) fn antlr_classpath_coordinates(
    version: &str,
) -> Result<Vec<String>> {
    match version {
        "4.9.1" => Ok(vec![
            "org.antlr:antlr4:4.9.1".to_string(),
            "org.antlr:antlr-runtime:3.5.2".to_string(),
            "org.antlr:antlr4-runtime:4.9.1".to_string(),
            "org.antlr:ST4:4.3".to_string(),
            "org.abego.treelayout:org.abego.treelayout.core:1.0.3".to_string(),
            "org.glassfish:javax.json:1.0.4".to_string(),
        ]),
        "4.13.1" => Ok(vec![
            "org.antlr:antlr4:4.13.1".to_string(),
            "org.antlr:antlr4-runtime:4.13.1".to_string(),
            "org.antlr:antlr-runtime:3.5.3".to_string(),
            "org.antlr:ST4:4.3.4".to_string(),
            "org.abego.treelayout:org.abego.treelayout.core:1.0.3".to_string(),
            "com.ibm.icu:icu4j:72.1".to_string(),
        ]),
        _ => {
            eyre::bail!("Unsupported ANTLR tool version: {version}");
        }
    }
}

fn antlr_grammars(context: &ExecutionContext<'_>) -> Result<Vec<PathBuf>> {
    let grammars = if let Some(project) = context
        .plan
        .catalog_project()
        .filter(|_| context.plan.is_catalog_release())
    {
        select_project_compile_grammars(project.receipt().files.keys().map(String::as_str))?
            .into_iter()
            .map(|relative| context.plan.minecraft_dir.join(relative))
            .collect::<Vec<_>>()
    } else {
        projected_compile_grammar_paths(&context.plan.minecraft_dir)?
    };
    for grammar in &grammars {
        context.bail_if_cancelled()?;
        context.assert_allowed_input(grammar)?;
    }
    Ok(grammars)
}

pub(in crate::jar_build::engine) fn run_antlr(
    context: &ExecutionContext<'_>,
    classpath: &[PathBuf],
    output_dir: &Path,
) -> Result<()> {
    context.bail_if_cancelled()?;
    let grammars = antlr_grammars(context)?;

    let mut fingerprint_paths = classpath.to_vec();
    fingerprint_paths.extend(grammars.iter().cloned());
    context.bail_if_cancelled()?;
    let fingerprint = input_fingerprint(
        context,
        "antlr-main",
        &fingerprint_paths,
        &[
            context.plan.java.cache_identity(),
            "-visitor -Xexact-output-dir".to_string(),
        ],
    )?;
    context.bail_if_cancelled()?;
    let state_path = output_dir.with_extension("inputs.sha1");
    let started = Instant::now();
    tracing::info!(
        target: ENGINE_TRACE_TARGET,
        "ANTLR main: start grammars={} output={}",
        grammars.len(),
        output_dir.display()
    );
    let cache_hit = if context.verify_compilation_outputs {
        verified_java_cache_matches(
            context,
            &state_path,
            &fingerprint,
            &[("sources", output_dir)],
        )?
    } else {
        cache_state_matches(context, &state_path, &fingerprint, &[output_dir])?
    };
    if cache_hit {
        tracing::info!(
            target: ENGINE_TRACE_TARGET,
            "ANTLR main: reused cached outputs in {} ms",
            started.elapsed().as_millis()
        );
        return Ok(());
    }

    context.bail_if_cancelled()?;
    reset_cache_directory(&context.plan.cache_dir, output_dir)?;
    context.bail_if_cancelled()?;
    let mut command = Command::new(&context.plan.java.executable);
    context.plan.host.configure_java_process(&mut command);
    let java_trust = context.plan.java_trust.configure_java(
        &mut command,
        false,
        context.plan.java.major_version,
    )?;
    apply_java4shell_mitigation_to_command(&mut command, &[], Some(&context.plan.host));
    command
        .arg("-cp")
        .arg(join_classpath(classpath))
        .arg("org.antlr.v4.Tool")
        .arg("-visitor")
        .arg("-Xexact-output-dir")
        .arg("-o")
        .arg(output_dir)
        .args(grammars);
    context.bail_if_cancelled()?;
    context.plan.recheck_named_inputs()?;
    context.plan.recheck_named_sdk()?;
    context.recheck_compiler_image()?;
    let output = run_command_capture_output(&context.cancellation_token, &mut command, "antlr")
        .wrap_err("Failed to run ANTLR")?;
    JavaTrust::recheck_optional(java_trust.as_deref())?;
    context.bail_if_cancelled()?;
    trace_subprocess_bytes(context.plan, "java-tool", "antlr", "stdout", &output.stdout);
    trace_subprocess_bytes(context.plan, "java-tool", "antlr", "stderr", &output.stderr);
    context.bail_if_cancelled()?;
    let log_path = write_antlr_console_log(output_dir, &output)?;
    context.bail_if_cancelled()?;
    if output.cancelled {
        eyre::bail!("ANTLR was cancelled by Ctrl+C. See {}", log_path.display());
    }
    if !output.status.success() {
        eyre::bail!(
            "ANTLR failed with {}. See {}",
            output.status,
            log_path.display()
        );
    }
    if context.verify_compilation_outputs {
        write_project_java_cache(
            context,
            &state_path,
            &fingerprint,
            &[("sources", output_dir)],
        )?;
    } else {
        write_cache_state(&state_path, &fingerprint)?;
    }
    context.bail_if_cancelled()?;
    tracing::info!(target: ENGINE_TRACE_TARGET, "ANTLR main: done in {} ms", started.elapsed().as_millis());
    Ok(())
}

fn write_antlr_console_log(output_dir: &Path, output: &CancellableOutput) -> Result<PathBuf> {
    let log_path = output_dir.parent().unwrap_or(output_dir).join("antlr.log");
    let mut log = Vec::new();
    log.extend_from_slice(b"--- stdout ---\n");
    log.extend_from_slice(&output.stdout);
    log.extend_from_slice(b"\n--- stderr ---\n");
    log.extend_from_slice(&output.stderr);
    fs::write(&log_path, log)
        .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;
    Ok(log_path)
}

fn projected_compile_grammar_paths(minecraft_dir: &Path) -> Result<Vec<PathBuf>> {
    let candidates = [
        "src/main/antlr/sfml/SFML.g4",
        "src/main/antlr/toml/TomlLexer.g4",
        "src/main/antlr/toml/TomlParser.g4",
        "src/main/antlr/antlr4/ANTLRv4Lexer.g4",
        "src/main/antlr/antlr4/ANTLRv4Parser.g4",
    ];
    let mut present = Vec::new();
    for relative in candidates {
        let path = minecraft_dir.join(relative);
        if path
            .try_exists()
            .wrap_err_with(|| format!("Failed to inspect projected grammar {}", path.display()))?
        {
            present.push(relative);
        }
    }
    select_project_compile_grammars(present).map(|paths| {
        paths
            .into_iter()
            .map(|relative| minecraft_dir.join(relative))
            .collect()
    })
}

#[cfg(test)]
mod projected_grammar_tests {
    use super::projected_compile_grammar_paths;
    use eyre::Result;
    use std::fs;

    #[test]
    fn projected_grammars_follow_optional_canvas_sources_and_require_complete_inputs() -> Result<()>
    {
        let fixture = tempfile::tempdir()?;
        let root = fixture.path();
        let baseline = [
            "src/main/antlr/sfml/SFML.g4",
            "src/main/antlr/toml/TomlLexer.g4",
            "src/main/antlr/toml/TomlParser.g4",
        ];
        for relative in baseline {
            let path = root.join(relative);
            fs::create_dir_all(path.parent().expect("grammar parent"))?;
            fs::write(path, b"grammar fixture")?;
        }
        assert_eq!(
            projected_compile_grammar_paths(root)?,
            baseline.map(|path| root.join(path))
        );
        let lexer = root.join("src/main/antlr/antlr4/ANTLRv4Lexer.g4");
        let parser = root.join("src/main/antlr/antlr4/ANTLRv4Parser.g4");
        fs::create_dir_all(lexer.parent().expect("grammar parent"))?;
        fs::write(&lexer, b"lexer fixture")?;
        drop(projected_compile_grammar_paths(root).unwrap_err());
        fs::write(&parser, b"parser fixture")?;
        let selected = projected_compile_grammar_paths(root)?;
        assert_eq!(selected.len(), 5);
        assert_eq!(&selected[3..], &[lexer, parser]);
        fs::remove_file(root.join(baseline[0]))?;
        drop(projected_compile_grammar_paths(root).unwrap_err());
        Ok(())
    }
}
