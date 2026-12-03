use super::named_jar::capture_named_package_hash;
use super::named_jar::require_named_jar_path;
use super::reviewed_special_source_file::ReviewedSpecialSourceFile;
use crate::jar_build::engine::compile::require_named_regular_file;
use crate::jar_build::engine::engine_mappings_compare_artifacts::required_property;
use crate::jar_build::engine::engine_mappings_compare_artifacts::rust_output_jar_path;
use crate::jar_build::engine::fresh_jar_output;
use crate::jar_build::engine::model::BuildPlan;
use crate::source_projection;
use eyre::Context;
use std::fs;
use std::fs::File;
use std::io;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn require_named_jar_output_path(
    project: &Path,
    path: &Path,
) -> eyre::Result<()> {
    require_named_jar_path(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("named Jar output has no parent"))?;
    let relative = parent
        .strip_prefix(project)
        .wrap_err("named Jar output escapes its owner")?;
    source_projection::native_project_target::inspect_cache_ancestors(
        project,
        &relative.to_string_lossy().replace('\\', "/"),
    )?;
    match fs::symlink_metadata(path) {
        Ok(metadata) => require_named_regular_file(path, &metadata)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn require_named_jar_output_absent(
    project: &Path,
    output: &Path,
) -> eyre::Result<()> {
    require_named_jar_output_path(project, output)?;
    match fs::symlink_metadata(output) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Ok(_) => {
            eyre::bail!(
                "named Jar refuses existing output of any kind; prior evidence is retained"
            );
        }
        Err(error) => Err(error.into()),
    }
}

pub(in crate::jar_build::engine) fn named_package_previous_output_removal_allowed(
    named: bool,
) -> bool {
    !named
}

pub(in crate::jar_build::engine) fn copy_named_neoform_package(
    input: &Path,
    output: &Path,
) -> eyre::Result<()> {
    let hash = capture_named_package_hash(input)?;
    let held = ReviewedSpecialSourceFile::read(input, &hash)?;
    require_named_jar_path(output)?;
    let mut source = File::open(input)?;
    let mut destination = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    io::copy(&mut source, &mut destination)?;
    destination.sync_all()?;
    drop(destination);
    held.recheck()?;
    eyre::ensure!(
        capture_named_package_hash(output)? == hash,
        "named NeoForge package copy changed bytes"
    );
    Ok(())
}

pub(in crate::jar_build::engine) fn existing_named_candidate(
    project: &Path,
    output: &Path,
) -> eyre::Result<bool> {
    require_named_jar_output_path(project, output)?;
    match fs::symlink_metadata(output) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let receipt = output.with_added_extension("sfm-release.json");
            require_named_jar_output_absent(project, &receipt)?;
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

pub(in crate::jar_build::engine) fn prepare_fresh_jar_output(
    plan: &BuildPlan,
) -> eyre::Result<Option<fresh_jar_output::FreshJarOutput>> {
    if plan.output_name.is_none() {
        return Ok(None);
    }
    eyre::ensure!(
        selected_project_jar_output(plan)? == plan.rust_output_jar,
        "fresh Jar final differs from its selected output name"
    );
    fresh_jar_output::FreshJarOutput::prepare(&plan.minecraft_dir, &plan.rust_output_jar).map(Some)
}

pub(in crate::jar_build::engine) fn selected_project_jar_output(
    plan: &BuildPlan,
) -> eyre::Result<PathBuf> {
    let default_output = rust_output_jar_path(
        &plan.minecraft_dir,
        required_property(&plan.properties, "mod_name")?,
        plan.minecraft_version.as_str(),
        required_property(&plan.properties, "mod_version")?,
    );
    match plan.output_name.as_deref() {
        Some(name) => fresh_jar_output::resolve(
            &plan.minecraft_dir,
            name,
            &default_output,
            &plan.gradle_output_jar,
        ),
        None => Ok(default_output),
    }
}

pub(in crate::jar_build::engine) fn project_package_writer_output<'a>(
    plan: &'a BuildPlan,
    fresh: Option<&'a fresh_jar_output::FreshJarOutput>,
) -> eyre::Result<&'a Path> {
    match (plan.output_name.as_ref(), fresh) {
        (None, None) => Ok(&plan.rust_output_jar),
        (Some(_), Some(output)) => {
            eyre::ensure!(
                output.path() == plan.rust_output_jar,
                "fresh Jar output authority changed"
            );
            output.recheck_absent()?;
            output.private_output_path()
        }
        _ => {
            eyre::bail!("fresh Jar writer lost its output admission");
        }
    }
}

pub(in crate::jar_build::engine) fn require_named_package_writer_absent(
    plan: &BuildPlan,
    writer: &Path,
    fresh: Option<&fresh_jar_output::FreshJarOutput>,
) -> eyre::Result<()> {
    eyre::ensure!(
        writer == project_package_writer_output(plan, fresh)?,
        "named Jar writer authority changed"
    );
    if fresh.is_some() {
        // The private SpecialSource output belongs to the selected shared
        // cache. Its create-only final publication remains projection-owned.
        require_named_jar_output_absent(&plan.cache_dir, writer)?;
        require_named_jar_output_absent(&plan.minecraft_dir, &plan.rust_output_jar)
    } else {
        require_named_jar_output_absent(&plan.minecraft_dir, writer)
    }
}
