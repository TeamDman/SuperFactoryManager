use super::super::graph::collect_files_under_cancellable;
use super::super::graph::input_fingerprint;
use super::super::graph::reset_cache_directory;
use super::super::graph::write_cache_state;
use super::super::graph::zip_name_to_path;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::checked_catalog_release_packaging_policy;
use crate::jar_build::engine::engine_mappings_compare_artifacts::relative_zip_name;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::stage_synthesized_antlr_grammar_resources;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::str::from_utf8;
use tracing::debug_span;

pub(in crate::jar_build::engine) fn stage_project_resources(
    context: &ExecutionContext<'_>,
    staging_dir: &Path,
    javac_resources_dir: &Path,
) -> eyre::Result<()> {
    let _stage_span = debug_span!(target: ENGINE_TRACE_TARGET,
        "stage_project_resources",
        output = %staging_dir.display(),
        javac_resources = %javac_resources_dir.display()
    )
    .entered();
    context.bail_if_cancelled()?;
    let release_policy = checked_catalog_release_packaging_policy(context.plan)?;
    let include_antlr = stage_synthesized_antlr_grammar_resources(release_policy);
    let main_resources = context
        .plan
        .minecraft_dir
        .join("src")
        .join("main")
        .join("resources");
    let generated_resources = context
        .plan
        .minecraft_dir
        .join("src")
        .join("generated")
        .join("resources");
    let can_reuse_staged = !context.plan.refresh
        && !context.plan.is_catalog_release()
        && context.plan.identity.is_catalog_owned();
    let stage_state_path = staging_dir.with_file_name("staged-resources.inputs.sha1");
    let stage_fingerprint = if can_reuse_staged {
        let mut fingerprint_paths = vec![
            main_resources.clone(),
            generated_resources.clone(),
            javac_resources_dir.to_path_buf(),
        ];
        if include_antlr {
            fingerprint_paths.push(
                context
                    .plan
                    .minecraft_dir
                    .join("src")
                    .join("main")
                    .join("antlr"),
            );
        }
        let mut extras = Vec::with_capacity(context.plan.properties.len() + 1);
        extras.push(format!("include-antlr:{include_antlr}"));
        for (key, value) in &context.plan.properties {
            extras.push(format!("prop:{key}={value}"));
        }
        Some(input_fingerprint(
            context,
            "stage-project-resources",
            &fingerprint_paths,
            &extras,
        )?)
    } else {
        None
    };
    if let Some(fingerprint) = &stage_fingerprint
        && staging_dir.is_dir()
        && fs::read_to_string(&stage_state_path).ok().as_deref() == Some(fingerprint.as_str())
        && fs::read_dir(staging_dir).is_ok_and(|mut entries| entries.next().is_some())
    {
        return Ok(());
    }
    {
        let _span =
            debug_span!(target: ENGINE_TRACE_TARGET, "stage_project_resources_reset_output")
                .entered();
        reset_cache_directory(&context.plan.cache_dir, staging_dir)?;
    };
    let mut written = BTreeSet::new();
    for root in [
        main_resources,
        generated_resources,
        javac_resources_dir.to_path_buf(),
    ] {
        context.bail_if_cancelled()?;
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "stage_project_resource_root",
            root = %root.display(),
            output = %staging_dir.display()
        )
        .entered();
        stage_resource_root(context, &root, staging_dir, &mut written)?;
    }
    if include_antlr {
        stage_antlr_grammar_resources(context, staging_dir, &mut written)?;
    }
    if let Some(fingerprint) = &stage_fingerprint {
        write_cache_state(&stage_state_path, fingerprint)?;
    }
    Ok(())
}

fn stage_antlr_grammar_resources(
    context: &ExecutionContext<'_>,
    staging_dir: &Path,
    written: &mut BTreeSet<String>,
) -> eyre::Result<()> {
    context.bail_if_cancelled()?;
    let root = context
        .plan
        .minecraft_dir
        .join("src")
        .join("main")
        .join("antlr");
    if !root.exists() {
        return Ok(());
    }
    context.assert_allowed_input(&root)?;

    let files = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "stage_antlr_grammar_resources_collect_files",
            root = %root.display()
        )
        .entered();
        collect_files_under_cancellable(context, &root)?
    };
    for path in files {
        context.bail_if_cancelled()?;
        if path.extension().and_then(|ext| ext.to_str()) != Some("g4") {
            continue;
        }
        context.assert_allowed_input(&path)?;
        let relative_name = relative_zip_name(&root, &path)?.to_ascii_lowercase();
        let name = format!("assets/sfm/grammar/{relative_name}");
        if !written.insert(name.clone()) {
            continue;
        }
        let output = zip_name_to_path(staging_dir, &name);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = fs::read(&path)?;
        fs::write(&output, bytes).wrap_err_with(|| {
            format!(
                "Failed to stage grammar resource {} to {}",
                path.display(),
                output.display()
            )
        })?;
    }
    Ok(())
}

fn stage_resource_root(
    context: &ExecutionContext<'_>,
    root: &Path,
    staging_dir: &Path,
    written: &mut BTreeSet<String>,
) -> eyre::Result<()> {
    context.bail_if_cancelled()?;
    if !root.exists() {
        return Ok(());
    }
    context.assert_allowed_input(root)?;

    let files = {
        let _span = debug_span!(target: ENGINE_TRACE_TARGET,
            "stage_resource_root_collect_files",
            root = %root.display()
        )
        .entered();
        collect_files_under_cancellable(context, root)?
    };
    for path in files {
        context.bail_if_cancelled()?;
        if path
            .components()
            .any(|component| component.as_os_str() == ".cache")
        {
            continue;
        }
        context.assert_allowed_input(&path)?;
        let name = relative_zip_name(root, &path)?;
        if !written.insert(name.clone()) {
            continue;
        }

        let raw = fs::read(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
        let bytes = if matches!(
            name.as_str(),
            "META-INF/mods.toml" | "META-INF/neoforge.mods.toml" | "pack.mcmeta"
        ) {
            let template_text = from_utf8(&raw)
                .wrap_err_with(|| format!("Failed to read resource {}", path.display()))?;
            expand_gradle_resource_template(template_text, &context.plan.properties)?.into_bytes()
        } else {
            raw
        };
        context.bail_if_cancelled()?;
        let output = zip_name_to_path(staging_dir, &name);
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&output, bytes)
            .wrap_err_with(|| format!("Failed to write staged resource {}", output.display()))?;
        context.bail_if_cancelled()?;
    }

    Ok(())
}

pub(in crate::jar_build::engine) fn expand_gradle_resource_template(
    content: &str,
    properties: &BTreeMap<String, String>,
) -> eyre::Result<String> {
    let mut output = String::new();
    let mut remaining = content;
    while let Some(start) = remaining.find("${") {
        output.push_str(&remaining[..start]);
        let after_start = &remaining[start + 2..];
        let Some(end) = after_start.find('}') else {
            eyre::bail!("Unclosed resource expansion placeholder in {content:?}");
        };
        let key = after_start[..end].trim();
        let value = properties
            .get(key)
            .ok_or_else(|| eyre::eyre!("Missing resource expansion property: {key}"))?;
        output.push_str(&decode_gradle_property_value(value));
        remaining = &after_start[end + 1..];
    }
    output.push_str(remaining);
    Ok(output)
}

fn decode_gradle_property_value(value: &str) -> String {
    let mut output = String::new();
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        match chars.next() {
            Some('n') => output.push('\n'),
            Some('r') => output.push('\r'),
            Some('t') => output.push('\t'),
            Some('\\') | None => output.push('\\'),
            Some(other) => {
                output.push('\\');
                output.push(other);
            }
        }
    }
    output
}
