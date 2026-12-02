use super::super::graph::collect_files_under;
use super::project_manifest::build_project_manifest;
use crate::jar_build::engine::JarJarIdentifier;
use crate::jar_build::engine::JarJarMetadata;
use crate::jar_build::engine::JarJarMetadataEntry;
use crate::jar_build::engine::JarJarVersion;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::engine_mappings_compare_artifacts::relative_zip_name;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::should_package_project_entry;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

pub(in crate::jar_build::engine) fn write_project_development_jar(
    context: &ExecutionContext<'_>,
    classes_dir: &Path,
    resources_dir: &Path,
    output: &Path,
) -> eyre::Result<()> {
    let manifest = build_project_manifest(context)?;
    context.assert_allowed_input(classes_dir)?;
    context.assert_allowed_input(resources_dir)?;
    let mut entries = BTreeMap::new();
    add_directory_to_jar_entries(context, &mut entries, classes_dir)?;
    add_directory_to_jar_entries(context, &mut entries, resources_dir)?;
    add_loader_jarjar_entries(context, &mut entries)?;

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let output_file =
        File::create(output).wrap_err_with(|| format!("Failed to create {}", output.display()))?;
    let mut writer = ZipWriter::new(output_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    writer
        .start_file("META-INF/MANIFEST.MF", options)
        .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;
    writer
        .write_all(manifest.as_bytes())
        .wrap_err_with(|| format!("Failed to write manifest to {}", output.display()))?;

    for (name, bytes) in entries {
        if name.eq_ignore_ascii_case("META-INF/MANIFEST.MF") {
            continue;
        }
        writer
            .start_file(name, options)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
        writer
            .write_all(&bytes)
            .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    }

    writer
        .finish()
        .wrap_err_with(|| format!("Failed to finish {}", output.display()))?;
    Ok(())
}

pub(in crate::jar_build::engine) fn add_loader_jarjar_entries(
    context: &ExecutionContext<'_>,
    entries: &mut BTreeMap<String, Vec<u8>>,
) -> eyre::Result<()> {
    if !matches!(
        context.plan.loader_toolchain.kind,
        LoaderToolchainKind::ForgeGradleForge | LoaderToolchainKind::NeoGradleUserdev
    ) {
        return Ok(());
    }

    let mut metadata_entries = Vec::new();
    let mut dependencies = context
        .plan
        .dependencies
        .iter()
        .filter(|dependency| dependency.configuration == "jarJar")
        .collect::<Vec<_>>();
    dependencies.sort_by(|left, right| {
        left.resolved_notation
            .cmp(&right.resolved_notation)
            .then_with(|| left.cache_path.cmp(&right.cache_path))
    });
    for dependency in dependencies {
        let coordinate = MavenCoordinate::parse(&dependency.resolved_notation)?;
        let bundle = dependency.bundle.as_ref().ok_or_else(|| {
            eyre::eyre!(
                "JarJar dependency `{}` is missing its schema v3 bundle policy",
                dependency.resolved_notation
            )
        })?;
        if coordinate.version != bundle.artifact_version {
            eyre::bail!(
                "JarJar dependency `{}` resolved version does not match bundle artifact_version `{}`",
                dependency.resolved_notation,
                bundle.artifact_version
            );
        }
        context.assert_allowed_input(&dependency.cache_path)?;
        let path = format!("META-INF/jarjar/{}", coordinate.file_name());
        let bytes = fs::read(&dependency.cache_path)
            .wrap_err_with(|| format!("Failed to read {}", dependency.cache_path.display()))?;
        if entries.insert(path.clone(), bytes).is_some() {
            eyre::bail!("Duplicate JarJar nested output path `{path}`");
        }
        metadata_entries.push(JarJarMetadataEntry {
            identifier: JarJarIdentifier {
                group: coordinate.group,
                artifact: coordinate.artifact,
            },
            version: JarJarVersion {
                range: bundle.accepted_version_range.clone(),
                artifact_version: bundle.artifact_version.clone(),
            },
            path,
            is_obfuscated: bundle.is_obfuscated,
        });
    }

    if metadata_entries.is_empty() {
        return Ok(());
    }

    let metadata = JarJarMetadata {
        jars: metadata_entries,
    };
    let mut metadata_json = facet_json::to_string_pretty(&metadata)?.replace('\n', "\r\n");
    metadata_json.push_str("\r\n");
    entries.insert(
        "META-INF/jarjar/metadata.json".to_string(),
        metadata_json.into_bytes(),
    );
    Ok(())
}

fn add_directory_to_jar_entries(
    context: &ExecutionContext<'_>,
    entries: &mut BTreeMap<String, Vec<u8>>,
    root: &Path,
) -> eyre::Result<()> {
    if !root.exists() {
        return Ok(());
    }
    context.assert_allowed_input(root)?;
    for path in collect_files_under(root)? {
        context.assert_allowed_input(&path)?;
        let name = relative_zip_name(root, &path)?;
        if !should_package_project_entry(&name) {
            continue;
        }
        if entries.contains_key(&name) {
            continue;
        }
        let bytes =
            fs::read(&path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
        entries.insert(name, bytes);
    }
    Ok(())
}
