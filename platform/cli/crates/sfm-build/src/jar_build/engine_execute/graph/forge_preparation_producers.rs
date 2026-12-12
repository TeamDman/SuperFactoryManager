use crate::jar_build::ArtifactId;
use crate::jar_build::SourceIdentifierMappingPath;
use crate::jar_build::SourceJarPath;
use crate::jar_build::authenticated_minecraft_inputs;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::apply_mcp_joined_patches;
use crate::jar_build::engine::copy_filtered_jar;
use crate::jar_build::engine::download_compile_child;
use crate::jar_build::engine::engine_mappings_compare_artifacts::generate_mojang_tsrg_mappings;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_parchment_parameters;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::extract_zip_entry_to_path;
use crate::jar_build::engine::inject_mcp_sources;
use crate::jar_build::engine::merge_zip_archives;
use crate::jar_build::engine::read_tsrg_original_classes;
use crate::jar_build::engine::write_minecraft_libraries_cfg;
use crate::jar_build::source_identifier_remapper::remap_source_jar_identifiers;
use eyre::Context as _;
use flate2::Compression;
use reqwest::blocking::Client;
use sfm_bytecode::AccessTransformerSet;
use sfm_bytecode::BinPatchBase;
use sfm_bytecode::BinPatchBundle;
use sfm_bytecode::BytecodeRemapper;
use sfm_bytecode::ClassHierarchy;
use sfm_bytecode::JarArchive;
use sfm_bytecode::JarEntry;
use sfm_bytecode::MappingFile;
use sfm_bytecode::MappingMergeOptions;
use sfm_bytecode::RemapperOptions;
use sfm_bytecode::extract_bundler_primary_jar;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tracing::info;
use tracing::info_span;
use tracing::instrument;

#[expect(
    clippy::too_many_lines,
    reason = "clean-slate MCP executor is being split incrementally"
)]
#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
pub(in crate::jar_build::engine) fn execute_mcp_config_joined_uncached(
    context: &ExecutionContext<'_>,
    reuse_project_outputs: bool,
    owned_output_root: Option<&Path>,
) -> eyre::Result<()> {
    let client = Client::builder()
        .user_agent("sfm-propagate-changes/no-gradle-toolchain")
        .build()
        .wrap_err("Failed to create HTTP client")?;
    let mcp_root = owned_output_root
        .unwrap_or(&context.plan.cache_dir)
        .join("mcp")
        .join(context.plan.minecraft_version.as_str())
        .join("joined");
    fs::create_dir_all(&mcp_root)?;
    let output = mcp_root.join("patch").join("joined-patched-sources.jar");
    if reuse_project_outputs && output.is_file() && !context.plan.refresh {
        info!(target: ENGINE_TRACE_TARGET,
            output = %output.display(),
            "mcp_config_joined cache hit"
        );
        info!(target: ENGINE_TRACE_TARGET,
            "Build node execute-mcp-config-joined: reusing {}",
            output.display()
        );
        context.write_node_state(
            "execute-mcp-config-joined",
            &["Minecraft client/server jars", "MCPConfig config.json"],
            &[output],
            "cached",
        )?;
        return Ok(());
    }
    info!(target: ENGINE_TRACE_TARGET,
        output = %output.display(),
        refresh = context.plan.refresh,
        "mcp_config_joined cache miss"
    );

    let client_jar = context.plan.minecraft_version_cache_dir.join("client.jar");
    let server_bundle = context
        .plan
        .minecraft_version_cache_dir
        .join("server-bundle.jar");
    let client_mappings = context.plan.minecraft_version_cache_dir.join("client.txt");

    download_compile_child(
        context,
        &client,
        authenticated_minecraft_inputs::MinecraftCompileDownload::ClientJar,
        &client_jar,
    )?;
    context.bail_if_cancelled()?;
    download_compile_child(
        context,
        &client,
        authenticated_minecraft_inputs::MinecraftCompileDownload::ServerJar,
        &server_bundle,
    )?;
    context.bail_if_cancelled()?;
    download_compile_child(
        context,
        &client,
        authenticated_minecraft_inputs::MinecraftCompileDownload::ClientMappings,
        &client_mappings,
    )?;
    context.bail_if_cancelled()?;

    context.assert_allowed_input(&client_jar)?;
    context.assert_allowed_input(&server_bundle)?;
    context.assert_allowed_input(&client_mappings)?;

    let mcp_config = context.artifact(ArtifactId::from("mcp-config"))?;
    context.assert_allowed_input(&mcp_config.cache_path)?;
    let data_dir = mcp_root.join("data");
    fs::create_dir_all(&data_dir)?;
    let joined_tsrg = data_dir.join("joined.tsrg");
    extract_zip_entry_to_path(&mcp_config.cache_path, "config/joined.tsrg", &joined_tsrg)?;
    context.bail_if_cancelled()?;

    let extract_server = mcp_root.join("extractServer").join("output.jar");
    extract_server_jar_in_memory(&server_bundle, &extract_server)?;

    let merged_mappings = mcp_root.join("mergeMappings").join("output.tsrg");
    merge_mcp_class_mappings_in_memory(&joined_tsrg, &client_mappings, &merged_mappings)?;

    let mapped_classes = read_tsrg_original_classes(&joined_tsrg)?;
    let stripped_client = mcp_root.join("stripClient").join("output.jar");
    copy_filtered_jar(&client_jar, &stripped_client, &mapped_classes)?;
    let stripped_server = mcp_root.join("stripServer").join("output.jar");
    copy_filtered_jar(&extract_server, &stripped_server, &mapped_classes)?;

    let merged_jar = mcp_root.join("merge").join("output.jar");
    context.run_java_tool(
        "tool-mergetool-1-1-5",
        &[],
        &[
            "--client".to_string(),
            stripped_client.display().to_string(),
            "--server".to_string(),
            stripped_server.display().to_string(),
            "--ann".to_string(),
            context.plan.minecraft_version.to_string(),
            "--output".to_string(),
            merged_jar.display().to_string(),
            "--inject".to_string(),
            "false".to_string(),
        ],
        &mcp_root.join("merge"),
    )?;

    let libraries_file = mcp_root.join("listLibraries").join("libraries.txt");
    write_minecraft_libraries_cfg(context, &client, &libraries_file)?;

    let renamed_jar = mcp_root.join("rename").join("output.jar");
    context.run_java_tool(
        "tool-fart",
        &[],
        &[
            "--input".to_string(),
            merged_jar.display().to_string(),
            "--output".to_string(),
            renamed_jar.display().to_string(),
            "--map".to_string(),
            merged_mappings.display().to_string(),
            "--cfg".to_string(),
            libraries_file.display().to_string(),
            "--ann-fix".to_string(),
            "--ids-fix".to_string(),
            "--src-fix".to_string(),
            "--record-fix".to_string(),
        ],
        &mcp_root.join("rename"),
    )?;

    let decompiled_jar = mcp_root.join("decompile").join("output.jar");
    context.run_java_tool(
        "tool-forgeflower",
        &["-Xmx4G"],
        &[
            "-din=1".to_string(),
            "-rbr=1".to_string(),
            "-dgs=1".to_string(),
            "-asc=1".to_string(),
            "-rsy=1".to_string(),
            "-iec=1".to_string(),
            "-jvn=1".to_string(),
            "-isl=0".to_string(),
            "-iib=1".to_string(),
            "-bsm=1".to_string(),
            "-dcl=1".to_string(),
            "-log=TRACE".to_string(),
            "-cfg".to_string(),
            libraries_file.display().to_string(),
            renamed_jar.display().to_string(),
            decompiled_jar.display().to_string(),
        ],
        &mcp_root.join("decompile"),
    )?;

    let injected_jar = mcp_root.join("inject").join("output.jar");
    inject_mcp_sources(&mcp_config.cache_path, &decompiled_jar, &injected_jar)?;

    apply_mcp_joined_patches(
        context,
        &mcp_config.cache_path,
        &injected_jar,
        &output,
        &mcp_root,
    )?;

    context.write_node_state(
        "execute-mcp-config-joined",
        &["Minecraft client/server jars", "MCPConfig config.json"],
        &[output],
        "complete",
    )?;
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "clean-slate Forge userdev executor is being split incrementally"
)]
#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
pub(in crate::jar_build::engine) fn execute_forge_userdev_uncached(
    context: &ExecutionContext<'_>,
    reuse_project_outputs: bool,
    project_at_override: Option<&Path>,
    owned_output_root: Option<&Path>,
) -> eyre::Result<()> {
    let client = Client::builder()
        .user_agent("sfm-propagate-changes/no-gradle-toolchain")
        .build()
        .wrap_err("Failed to create HTTP client")?;
    let forge_root = owned_output_root
        .unwrap_or(&context.plan.cache_dir)
        .join("forge")
        .join(context.plan.minecraft_version.as_str());
    fs::create_dir_all(&forge_root)?;
    let mappings_root = forge_root.join("mappings");
    let srg_to_official = mappings_root.join("srg_to_official.tsrg");
    let official_to_srg = mappings_root.join("official_to_srg.tsrg");
    let official_sources = forge_root.join("sources").join("combined-official.jar");
    let deobfuscated_sources = forge_root.join("sources").join("combined-deobfuscated.jar");
    let output = forge_root.join("classes").join("dev-compile.jar");
    if reuse_project_outputs
        && output.is_file()
        && official_sources.is_file()
        && deobfuscated_sources.is_file()
        && srg_to_official.is_file()
        && official_to_srg.is_file()
        && !context.plan.refresh
    {
        info!(target: ENGINE_TRACE_TARGET,
            output = %output.display(),
            "forge_userdev cache hit"
        );
        info!(target: ENGINE_TRACE_TARGET,
            "Build node execute-forge-userdev: reusing {}",
            output.display()
        );
        context.write_node_state(
            "execute-forge-userdev",
            &["Forge userdev", "MCPConfig joined outputs"],
            &[
                output.clone(),
                official_sources.clone(),
                deobfuscated_sources.clone(),
            ],
            "cached",
        )?;
        return Ok(());
    }
    info!(target: ENGINE_TRACE_TARGET,
        output = %output.display(),
        refresh = context.plan.refresh,
        "forge_userdev cache miss"
    );

    let mcp_sources = context.mcp_output_path("patch/joined-patched-sources.jar")?;
    if !mcp_sources.is_file() {
        eyre::bail!(
            "Forge userdev requires MCP joined sources first: {}",
            mcp_sources.display()
        );
    }

    let userdev = context.artifact(ArtifactId::from("forge-userdev"))?;
    let forge_sources = context.artifact(ArtifactId::from("forge-sources"))?;
    let forge_universal = context.artifact(ArtifactId::from("forge-universal"))?;
    context.assert_allowed_input(&userdev.cache_path)?;
    context.assert_allowed_input(&forge_sources.cache_path)?;
    context.assert_allowed_input(&forge_universal.cache_path)?;

    let patched_minecraft_sources = forge_root.join("sourcePatches").join("minecraft-srg.jar");
    context.run_java_tool(
        "tool-diffpatch",
        &[],
        &[
            "--patch".to_string(),
            "--mode".to_string(),
            "OFFSET".to_string(),
            "--archive".to_string(),
            "ZIP".to_string(),
            "--archive-rejects".to_string(),
            "ZIP".to_string(),
            "--prefix".to_string(),
            "patches/".to_string(),
            "--output".to_string(),
            patched_minecraft_sources.display().to_string(),
            "--reject".to_string(),
            forge_root
                .join("sourcePatches")
                .join("rejects.zip")
                .display()
                .to_string(),
            mcp_sources.display().to_string(),
            userdev.cache_path.display().to_string(),
        ],
        &forge_root.join("sourcePatches"),
    )?;
    context.bail_if_cancelled()?;

    let combined_srg_sources = forge_root.join("sources").join("combined-srg.jar");
    merge_zip_archives(
        &[
            patched_minecraft_sources.clone(),
            forge_sources.cache_path.clone(),
        ],
        &combined_srg_sources,
    )?;

    let client_mappings = context.plan.minecraft_version_cache_dir.join("client.txt");
    let server_mappings = context.plan.minecraft_version_cache_dir.join("server.txt");
    download_compile_child(
        context,
        &client,
        authenticated_minecraft_inputs::MinecraftCompileDownload::ClientMappings,
        &client_mappings,
    )?;
    context.bail_if_cancelled()?;
    download_compile_child(
        context,
        &client,
        authenticated_minecraft_inputs::MinecraftCompileDownload::ServerMappings,
        &server_mappings,
    )?;
    context.bail_if_cancelled()?;
    fs::create_dir_all(&mappings_root)?;
    let obf_to_official = mappings_root.join("obf_to_official.tsrg");
    let parchment_parameters = context
        .artifact(ArtifactId::from("parchment-data"))
        .ok()
        .map(|artifact| read_parchment_parameters(&artifact.cache_path))
        .transpose()?;
    generate_mojang_tsrg_mappings(
        &context.mcp_output_path("mergeMappings/output.tsrg")?,
        &[client_mappings, server_mappings],
        parchment_parameters.as_ref(),
        &obf_to_official,
        &srg_to_official,
        &official_to_srg,
    )?;
    context.bail_if_cancelled()?;

    context.run_java_tool(
        "tool-fart",
        &[],
        &[
            "--input".to_string(),
            combined_srg_sources.display().to_string(),
            "--output".to_string(),
            official_sources.display().to_string(),
            "--map".to_string(),
            srg_to_official.display().to_string(),
            "--src-fix".to_string(),
            "--record-fix".to_string(),
        ],
        &forge_root.join("remapSources"),
    )?;
    remap_source_jar_identifiers(
        &SourceJarPath::new(official_sources.clone()),
        &SourceIdentifierMappingPath::new(srg_to_official.clone()),
        &SourceJarPath::new(deobfuscated_sources.clone()),
    )?;

    let clean_named_minecraft = context.mcp_output_path("rename/output.jar")?;
    let project_at = context
        .plan
        .minecraft_dir
        .join("src")
        .join("main")
        .join("resources")
        .join("META-INF")
        .join("accesstransformer.cfg");
    let project_at = project_at_override.unwrap_or(&project_at);
    produce_forge_dev_compile_jar_in_memory(
        &clean_named_minecraft,
        &userdev.cache_path,
        &forge_universal.cache_path,
        project_at,
        &srg_to_official,
        &output,
    )?;
    if !output.is_file() {
        eyre::bail!(
            "Rust bytecode pipeline completed without producing mapped Forge dev compile jar {}",
            output.display()
        );
    }
    context.write_node_state(
        "execute-forge-userdev",
        &["Forge userdev", "MCPConfig joined outputs"],
        &[output, official_sources],
        "complete",
    )
}

fn produce_forge_dev_compile_jar_in_memory(
    clean_named_minecraft: &Path,
    userdev_jar: &Path,
    forge_universal_jar: &Path,
    project_at: &Path,
    srg_to_official: &Path,
    output: &Path,
) -> eyre::Result<()> {
    let _span = info_span!(
        target: ENGINE_TRACE_TARGET,
        "forge_dev_compile_rust_pipeline",
        output = %output.display(),
    )
    .entered();

    let mut patched = JarArchive::read_from_path(clean_named_minecraft)
        .wrap_err_with(|| format!("Failed to read {}", clean_named_minecraft.display()))?;
    let userdev = JarArchive::read_from_path(userdev_jar)
        .wrap_err_with(|| format!("Failed to read {}", userdev_jar.display()))?;
    let universal = JarArchive::read_from_path(forge_universal_jar)
        .wrap_err_with(|| format!("Failed to read {}", forge_universal_jar.display()))?;

    let lzma_bytes = userdev
        .entries
        .iter()
        .find(|entry| entry.name == "joined.lzma")
        .map(|entry| entry.bytes.as_slice())
        .ok_or_else(|| eyre::eyre!("Missing joined.lzma in {}", userdev_jar.display()))?;
    let bundle = BinPatchBundle::parse_lzma(lzma_bytes)
        .wrap_err("Failed to parse Forge joined.lzma binary patches")?;
    let patched_count = bundle
        .apply_to_archive(&mut patched, BinPatchBase::Joined)
        .wrap_err("Failed to apply Forge joined.lzma binary patches")?;

    let mut merged_map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for source in [&patched, &universal] {
        for entry in &source.entries {
            merged_map
                .entry(entry.name.clone())
                .or_insert_with(|| entry.bytes.clone());
        }
    }
    let mut merged = JarArchive {
        entries: merged_map
            .into_iter()
            .map(|(name, bytes)| JarEntry { name, bytes })
            .collect(),
    };

    let mut ats = AccessTransformerSet::new();
    for entry in &userdev.entries {
        if entry.name == "ats/accesstransformer.cfg" {
            let text = String::from_utf8(entry.bytes.clone())
                .wrap_err("Forge userdev ats/accesstransformer.cfg is not valid UTF-8")?;
            ats.load_str(&text, &entry.name)?;
        }
    }
    let project_at_text = fs::read_to_string(project_at)
        .wrap_err_with(|| format!("Failed to read project AT {}", project_at.display()))?;
    ats.load_str(&project_at_text, "project-accesstransformer.cfg")?;
    // Ensure MultilineTextField$StringView is widened in both the inner class and outer InnerClasses.
    ats.load_str(
        "public net.minecraft.client.gui.components.MultilineTextField$StringView\n",
        "multiline-string-view-at",
    )?;
    let transformed_count = ats
        .transform_archive(&mut merged)
        .wrap_err("Failed to apply AccessTransformers to Forge dev-compile archive")?;

    let mapping_text = fs::read_to_string(srg_to_official)
        .wrap_err_with(|| format!("Failed to read {}", srg_to_official.display()))?;
    let mapping = MappingFile::parse_tsrg(&mapping_text)
        .wrap_err("Failed to parse srg_to_official.tsrg for Forge dev-compile remap")?;
    let mut hierarchy = ClassHierarchy::new();
    hierarchy
        .add_archive(&merged)
        .wrap_err("Failed to index Forge dev-compile class hierarchy")?;
    let remapper = BytecodeRemapper::new(
        &mapping,
        &hierarchy,
        RemapperOptions {
            fix_source_file: false,
            fix_records: true,
            strip_signatures: false,
            srg_member_constants: None,
        },
    );
    let output_archive = remapper
        .remap_archive(&merged)
        .wrap_err("Failed to remap Forge dev-compile classes from SRG to official")?;
    output_archive
        .write_to_path(output, Compression::fast())
        .wrap_err_with(|| format!("Failed to write {}", output.display()))?;
    info!(
        target: ENGINE_TRACE_TARGET,
        patched_count,
        transformed_count,
        entries = output_archive.entries.len(),
        output = %output.display(),
        "Produced Forge dev-compile JAR via fused Rust bytecode pipeline"
    );
    Ok(())
}

fn extract_server_jar_in_memory(server_bundle: &Path, extract_server: &Path) -> eyre::Result<()> {
    let _span = info_span!(
        target: ENGINE_TRACE_TARGET,
        "mcp_rust_bundler_extract",
        input = %server_bundle.display(),
        output = %extract_server.display(),
    )
    .entered();
    let bundle_bytes = fs::read(server_bundle)
        .wrap_err_with(|| format!("Failed to read {}", server_bundle.display()))?;
    let extracted = extract_bundler_primary_jar(&bundle_bytes).wrap_err_with(|| {
        format!(
            "Failed to extract server JAR from bundler {}",
            server_bundle.display()
        )
    })?;
    if let Some(parent) = extract_server.parent() {
        fs::create_dir_all(parent)?;
    }
    let server_bytes = extracted.unwrap_or(bundle_bytes);
    fs::write(extract_server, server_bytes)
        .wrap_err_with(|| format!("Failed to write {}", extract_server.display()))
}

fn merge_mcp_class_mappings_in_memory(
    joined_tsrg: &Path,
    client_mappings: &Path,
    merged_mappings: &Path,
) -> eyre::Result<()> {
    let _span = info_span!(
        target: ENGINE_TRACE_TARGET,
        "mcp_rust_merge_mappings",
        output = %merged_mappings.display(),
    )
    .entered();
    let left_text = fs::read_to_string(joined_tsrg)
        .wrap_err_with(|| format!("Failed to read {}", joined_tsrg.display()))?;
    let right_text = fs::read_to_string(client_mappings)
        .wrap_err_with(|| format!("Failed to read {}", client_mappings.display()))?;
    let left =
        MappingFile::parse_tsrg(&left_text).wrap_err("Failed to parse MCPConfig joined.tsrg")?;
    let right = MappingFile::parse_proguard(&right_text)
        .wrap_err("Failed to parse Mojang client.txt mappings")?
        .reverse();
    let merged = left.merge_installer_tools(&right, MappingMergeOptions::classes_only());
    if let Some(parent) = merged_mappings.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(merged_mappings, merged.write_tsrg2())
        .wrap_err_with(|| format!("Failed to write {}", merged_mappings.display()))
}
