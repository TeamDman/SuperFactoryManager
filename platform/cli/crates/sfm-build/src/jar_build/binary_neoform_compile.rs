use super::apply_java4shell_mitigation_to_command;
use super::engine::MinecraftPlan;
use super::nfrt_child_process::OwnedChild;
use super::nfrt_launch_contract::NfrtFunctionExport;
use super::nfrt_launch_contract::PreparedNfrtInvocationInput;
use super::nfrt_preparation_phase::NfrtPreparationPhase;
use crate::cancellation::CancellationToken;
use crate::source_projection::nfrt_tool_sdk::NfrtToolSdk;
use eyre::Context as _;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use flate2::Compression;
use rayon::prelude::IntoParallelIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_bytecode::AccessTransformerSet;
use sfm_bytecode::BinPatchBase;
use sfm_bytecode::BinPatchBundle;
use sfm_bytecode::JarArchive;
use sfm_bytecode::JarEntry;
use sfm_bytecode::MappingFile;
use sfm_bytecode::MappingMergeOptions;
use sfm_bytecode::extract_bundler_primary_jar;
use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::str::from_utf8;
use std::thread::sleep;
use std::time::Duration;
use std::time::Instant;

#[derive(Debug, Facet)]
struct NeoformLibrariesConfig {
    #[facet(default)]
    libraries: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Facet)]
struct UserdevBinaryConfig {
    #[facet(default)]
    binpatches: Option<String>,
    #[facet(default)]
    ats: Option<String>,
    #[facet(default)]
    interfaces: Option<String>,
}

/// Produces the NeoForge+Minecraft compile `classes.jar` directly from authenticated in-memory
/// snapshots without decompiling (`Vineflower`), source-patching (`DiffPatch`), JST, or
/// recompiling Minecraft's 8,000+ Java files.
///
/// Supports both:
/// - Unobfuscated `26.1.2+` (`preProcessJar` + `patches.lzma` + ATs + `neoforge:universal`)
/// - Obfuscated `1.20.2`–`1.21.1` (`extractServer` + `mergeMappings` + `strip` in Rust +
///   pinned `mergetool` + pinned `AutoRenamingTool` + `joined.lzma` + ATs + `neoforge:universal`)
///
/// # Errors
/// Returns an error if required pinned inputs are missing, a pinned tool exits non-zero,
/// an Adler-32 binary-patch checksum mismatches, or `interfaces.json` is unexpectedly declared.
pub(crate) fn produce_binary_neoform_classes_jar(
    prepared: &PreparedNfrtInvocationInput,
    sdk: &mut NfrtToolSdk,
    minecraft: &MinecraftPlan,
    sfm_access_transformer: Option<&[u8]>,
    cancellation: &CancellationToken,
) -> Result<Vec<u8>> {
    let mc_version = &prepared.receipt().minecraft_version;
    let _span = tracing::info_span!("binary_neoform_compile", mc = %mc_version).entered();
    let total_phase = NfrtPreparationPhase::start("binary_neoform.total");
    cancellation.bail_if_cancelled()?;
    sdk.recheck()?;
    prepared.recheck_java_trust()?;

    let functions = &prepared.receipt().functions;
    let result = if let Some(preprocess_fn) = functions.iter().find(|f| f.node == "preProcessJar") {
        produce_unobfuscated_binary_classes_jar(
            prepared,
            sdk,
            minecraft,
            preprocess_fn,
            sfm_access_transformer,
            cancellation,
        )
    } else {
        produce_obfuscated_binary_classes_jar(
            prepared,
            sdk,
            minecraft,
            sfm_access_transformer,
            cancellation,
        )
    };
    total_phase.finish(result)
}

fn produce_unobfuscated_binary_classes_jar(
    prepared: &PreparedNfrtInvocationInput,
    sdk: &mut NfrtToolSdk,
    minecraft: &MinecraftPlan,
    preprocess_fn: &NfrtFunctionExport,
    sfm_access_transformer: Option<&[u8]>,
    cancellation: &CancellationToken,
) -> Result<Vec<u8>> {
    let client_bytes = snapshot_by_url(prepared, &minecraft.client_jar_url, "client.jar")?;
    let server_bytes = snapshot_by_url(prepared, &minecraft.server_jar_url, "server.jar")?;
    let userdev_bytes = snapshot_by_coordinate_predicate(
        prepared,
        |coord| coord.starts_with("net.neoforged:neoforge:") && coord.ends_with(":userdev"),
        "neoforge:userdev",
    )?;
    let universal_bytes = snapshot_by_coordinate_predicate(
        prepared,
        |coord| coord.starts_with("net.neoforged:neoforge:") && coord.ends_with(":universal"),
        "neoforge:universal",
    )?;

    let work = tempfile::tempdir().wrap_err("Failed to create binary NeoForm scratch dir")?;
    let client_path = work.path().join("client.jar");
    let server_path = work.path().join("server.jar");
    let preprocessed_path = work.path().join("preprocessed.jar");

    let stage_phase = NfrtPreparationPhase::start("binary_neoform.stage_inputs");
    let tool_classpath = stage_tool_classpath(prepared, &preprocess_fn.classpath, work.path())?;
    let write_pair = [(&client_path, client_bytes), (&server_path, server_bytes)];
    let write_results: Vec<Result<()>> = write_pair
        .into_par_iter()
        .map(|(path, bytes)| {
            fs::write(path, bytes).wrap_err_with(|| format!("Failed to stage {}", path.display()))
        })
        .collect();
    for result in write_results {
        result?;
    }
    stage_phase.finish(Ok(()))?;

    let mut vars = BTreeMap::new();
    vars.insert(
        "{inputClientJar}",
        client_path.to_string_lossy().into_owned(),
    );
    vars.insert(
        "{inputServerJar}",
        server_path.to_string_lossy().into_owned(),
    );
    vars.insert("{output}", preprocessed_path.to_string_lossy().into_owned());

    NfrtPreparationPhase::run("binary_neoform.preProcessJar", || {
        run_pinned_java_function(
            prepared,
            sdk,
            preprocess_fn,
            &tool_classpath,
            &vars,
            work.path(),
            cancellation,
        )
    })?;

    NfrtPreparationPhase::run("binary_neoform.rust_patch_at_package", || {
        let archive = JarArchive::read_from_path(&preprocessed_path)?;
        finalize_patched_archive(
            archive,
            userdev_bytes,
            universal_bytes,
            sfm_access_transformer,
            "patches.lzma",
        )
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "Keeps the full obfuscated extract/mergeMappings/strip/mergetool/ART/binpatch sequence linear and auditable."
)]
fn produce_obfuscated_binary_classes_jar(
    prepared: &PreparedNfrtInvocationInput,
    sdk: &mut NfrtToolSdk,
    minecraft: &MinecraftPlan,
    sfm_access_transformer: Option<&[u8]>,
    cancellation: &CancellationToken,
) -> Result<Vec<u8>> {
    let functions = &prepared.receipt().functions;
    let merge_fn = functions
        .iter()
        .find(|f| f.node == "merge")
        .ok_or_else(|| eyre::eyre!("NeoForm recipe is missing 'merge' function"))?;
    let rename_fn = functions
        .iter()
        .find(|f| f.node == "rename")
        .ok_or_else(|| eyre::eyre!("NeoForm recipe is missing 'rename' function"))?;

    let client_bytes = snapshot_by_url(prepared, &minecraft.client_jar_url, "client.jar")?;
    let server_bytes = snapshot_by_url(prepared, &minecraft.server_jar_url, "server.jar")?;
    let client_mappings_url = minecraft
        .client_mappings_url
        .as_deref()
        .ok_or_else(|| eyre::eyre!("Obfuscated NeoForm recipe requires client mappings URL"))?;
    let client_txt_bytes = snapshot_by_url(prepared, client_mappings_url, "client.txt")?;
    let neoform_bytes = snapshot_by_coordinate_predicate(
        prepared,
        |coord| coord.starts_with("net.neoforged:neoform:") && coord.ends_with("@zip"),
        "neoform@zip",
    )?;
    let userdev_bytes = snapshot_by_coordinate_predicate(
        prepared,
        |coord| coord.starts_with("net.neoforged:neoforge:") && coord.ends_with(":userdev"),
        "neoforge:userdev",
    )?;
    let universal_bytes = snapshot_by_coordinate_predicate(
        prepared,
        |coord| coord.starts_with("net.neoforged:neoforge:") && coord.ends_with(":universal"),
        "neoforge:universal",
    )?;

    let work = tempfile::tempdir().wrap_err("Failed to create binary NeoForm scratch dir")?;
    let stripped_client_path = work.path().join("strip-client.jar");
    let stripped_server_path = work.path().join("strip-server.jar");
    let merged_mappings_path = work.path().join("merged.tsrg");
    let libs_cfg_path = work.path().join("libraries.txt");

    let (merge_cp, rename_cp) =
        NfrtPreparationPhase::run("binary_neoform.rust_extract_merge_strip", || {
            let neoform = JarArchive::read_from_bytes(neoform_bytes)?;
            let joined_tsrg = neoform
                .entries
                .iter()
                .find(|entry| entry.name == "config/joined.tsrg")
                .map(|entry| entry.bytes.as_slice())
                .ok_or_else(|| eyre::eyre!("NeoForm zip is missing config/joined.tsrg"))?;
            let config_json = neoform
                .entries
                .iter()
                .find(|entry| entry.name == "config.json")
                .map(|entry| entry.bytes.as_slice())
                .ok_or_else(|| eyre::eyre!("NeoForm zip is missing config.json"))?;
            let neoform_libs: NeoformLibrariesConfig =
                facet_json::from_str(from_utf8(config_json)?)
                    .wrap_err("Failed to parse NeoForm config.json libraries")?;
            let extra_lib_coords = neoform_libs
                .libraries
                .get("joined")
                .map_or(&[][..], Vec::as_slice);

            let (strip_res, map_and_libs_res) = rayon::join(
                || -> Result<()> {
                    let (client_res, server_res) = rayon::join(
                        || write_stripped_classes(client_bytes, &stripped_client_path),
                        || {
                            let server_inner = extract_bundler_primary_jar(server_bytes)?;
                            let effective = server_inner.as_deref().unwrap_or(server_bytes);
                            write_stripped_classes(effective, &stripped_server_path)
                        },
                    );
                    client_res?;
                    server_res
                },
                || -> Result<()> {
                    let left = MappingFile::parse_tsrg(from_utf8(joined_tsrg)?)?;
                    let right =
                        MappingFile::parse_proguard(from_utf8(client_txt_bytes)?)?.reverse();
                    let merged = left.merge_installer_tools(
                        &right,
                        MappingMergeOptions::classes_fields_methods(),
                    );
                    fs::write(&merged_mappings_path, merged.write_tsrg2())?;
                    stage_libraries_cfg(
                        prepared,
                        minecraft,
                        extra_lib_coords,
                        &work.path().join("libs"),
                        &libs_cfg_path,
                    )
                },
            );
            strip_res?;
            map_and_libs_res?;

            let merge_cp = stage_tool_classpath(prepared, &merge_fn.classpath, work.path())?;
            let rename_cp = stage_tool_classpath(prepared, &rename_fn.classpath, work.path())?;
            Ok((merge_cp, rename_cp))
        })?;

    let merged_jar_path = work.path().join("merged.jar");
    let mut merge_vars = BTreeMap::new();
    merge_vars.insert(
        "{client}",
        stripped_client_path.to_string_lossy().into_owned(),
    );
    merge_vars.insert(
        "{server}",
        stripped_server_path.to_string_lossy().into_owned(),
    );
    merge_vars.insert("{version}", prepared.receipt().minecraft_version.clone());
    merge_vars.insert("{output}", merged_jar_path.to_string_lossy().into_owned());
    NfrtPreparationPhase::run("binary_neoform.merge", || {
        run_pinned_java_function(
            prepared,
            sdk,
            merge_fn,
            &merge_cp,
            &merge_vars,
            work.path(),
            cancellation,
        )
    })?;

    let renamed_jar_path = work.path().join("renamed.jar");
    let mut rename_vars = BTreeMap::new();
    rename_vars.insert("{input}", merged_jar_path.to_string_lossy().into_owned());
    rename_vars.insert("{output}", renamed_jar_path.to_string_lossy().into_owned());
    rename_vars.insert(
        "{mappings}",
        merged_mappings_path.to_string_lossy().into_owned(),
    );
    rename_vars.insert("{libraries}", libs_cfg_path.to_string_lossy().into_owned());
    NfrtPreparationPhase::run("binary_neoform.rename", || {
        run_pinned_java_function(
            prepared,
            sdk,
            rename_fn,
            &rename_cp,
            &rename_vars,
            work.path(),
            cancellation,
        )
    })?;

    NfrtPreparationPhase::run("binary_neoform.rust_patch_at_package", || {
        let archive = JarArchive::read_from_path(&renamed_jar_path)?;
        finalize_patched_archive(
            archive,
            userdev_bytes,
            universal_bytes,
            sfm_access_transformer,
            "joined.lzma",
        )
    })
}

fn finalize_patched_archive(
    mut archive: JarArchive,
    userdev_bytes: &[u8],
    universal_bytes: &[u8],
    sfm_access_transformer: Option<&[u8]>,
    default_binpatches: &str,
) -> Result<Vec<u8>> {
    let (userdev, universal) = rayon::join(
        || JarArchive::read_from_bytes(userdev_bytes),
        || JarArchive::read_from_bytes(universal_bytes),
    );
    let userdev = userdev?;
    let universal = universal?;

    let userdev_cfg: UserdevBinaryConfig = if let Some(cfg_entry) = userdev
        .entries
        .iter()
        .find(|entry| entry.name == "config.json")
    {
        facet_json::from_str(from_utf8(&cfg_entry.bytes)?)
            .wrap_err("Failed to parse neoforge:userdev config.json")?
    } else {
        UserdevBinaryConfig {
            binpatches: None,
            ats: None,
            interfaces: None,
        }
    };
    ensure!(
        userdev_cfg
            .interfaces
            .as_deref()
            .is_none_or(|value| value.trim().is_empty()),
        "NeoForge userdev declares interface injections ({:?}), which binary-first compile does not support yet",
        userdev_cfg.interfaces
    );

    let binpatch_entry_name = userdev_cfg
        .binpatches
        .as_deref()
        .filter(|name| !name.is_empty())
        .unwrap_or(default_binpatches);
    let patch_bytes = userdev
        .entries
        .iter()
        .find(|entry| entry.name == binpatch_entry_name)
        .map(|entry| entry.bytes.as_slice())
        .ok_or_else(|| eyre::eyre!("neoforge:userdev is missing {binpatch_entry_name}"))?;

    let bundle = BinPatchBundle::parse_lzma(patch_bytes)?;
    let patched_count = bundle.apply_to_archive(&mut archive, BinPatchBase::Joined)?;

    // Overlay neoforge:universal entries on top of the patched Minecraft archive.
    let mut merged: BTreeMap<String, Vec<u8>> = archive
        .entries
        .into_iter()
        .map(|entry| (entry.name, entry.bytes))
        .collect();
    for entry in universal.entries {
        merged.insert(entry.name, entry.bytes);
    }
    let mut final_archive = JarArchive {
        entries: merged
            .into_iter()
            .map(|(name, bytes)| JarEntry { name, bytes })
            .collect(),
    };

    // Apply NeoForge userdev ATs + project SFM ATs.
    let mut ats = AccessTransformerSet::new();
    let ats_prefix = userdev_cfg.ats.as_deref().unwrap_or("ats/");
    for entry in &userdev.entries {
        if !ats_prefix.is_empty()
            && entry.name.starts_with(ats_prefix)
            && has_extension(&entry.name, "cfg")
        {
            let text = from_utf8(&entry.bytes)
                .wrap_err_with(|| format!("Invalid UTF-8 in userdev AT {}", entry.name))?;
            ats.load_str(text, &entry.name)?;
        }
    }
    if let Some(sfm_at) = sfm_access_transformer {
        let text = from_utf8(sfm_at).wrap_err("Invalid UTF-8 in SFM accesstransformer.cfg")?;
        ats.load_str(text, "sfm/accesstransformer.cfg")?;
    }
    let at_count = ats.transform_archive(&mut final_archive)?;
    final_archive.strip_signatures();
    tracing::info!(
        patched_classes = patched_count,
        at_transformed_classes = at_count,
        final_entries = final_archive.entries.len(),
        "Binary-first NeoForm classes.jar assembled in memory"
    );

    final_archive.write_to_bytes(Compression::fast())
}

fn write_stripped_classes(jar_bytes: &[u8], output_path: &Path) -> Result<()> {
    let archive = JarArchive::read_from_bytes(jar_bytes)?;
    let stripped = JarArchive {
        entries: archive
            .entries
            .into_iter()
            .filter(|entry| has_extension(&entry.name, "class"))
            .collect(),
    };
    stripped.write_to_path(output_path, Compression::none())
}

fn stage_libraries_cfg(
    prepared: &PreparedNfrtInvocationInput,
    minecraft: &MinecraftPlan,
    extra_lib_coords: &[String],
    libs_dir: &Path,
    cfg_path: &Path,
) -> Result<()> {
    fs::create_dir_all(libs_dir)?;
    let mut to_stage: Vec<(PathBuf, &[u8])> = Vec::new();
    for (index, input) in prepared.receipt().inputs.iter().enumerate() {
        let is_mc_lib = input.origin == "authenticated_minecraft_child"
            && input.exact_url.as_deref() != Some(minecraft.client_jar_url.as_str())
            && input.exact_url.as_deref() != Some(minecraft.server_jar_url.as_str())
            && input.exact_url.as_deref() != minecraft.client_mappings_url.as_deref()
            && input.exact_url.as_deref() != minecraft.server_mappings_url.as_deref()
            && has_extension(&input.request_key, "jar");
        let is_extra_lib = input
            .coordinate
            .as_deref()
            .is_some_and(|coord| extra_lib_coords.iter().any(|wanted| wanted == coord));
        if is_mc_lib || is_extra_lib {
            let file_path = libs_dir.join(format!("lib-{index:04}.jar"));
            to_stage.push((file_path, prepared.snapshots()[index].as_ref()));
        }
    }

    let write_results: Vec<Result<()>> = to_stage
        .iter()
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(path, bytes)| {
            fs::write(path, bytes)
                .wrap_err_with(|| format!("Failed to stage library {}", path.display()))
        })
        .collect();
    for result in write_results {
        result?;
    }

    let mut cfg_text = String::with_capacity(to_stage.len() * 64);
    for (path, _) in &to_stage {
        let _ = writeln!(cfg_text, "-e={}", path.display());
    }
    fs::write(cfg_path, cfg_text)
        .wrap_err_with(|| format!("Failed to write {}", cfg_path.display()))
}

fn stage_tool_classpath(
    prepared: &PreparedNfrtInvocationInput,
    coords: &[String],
    work_dir: &Path,
) -> Result<Vec<PathBuf>> {
    let tools_dir = work_dir.join("tools");
    fs::create_dir_all(&tools_dir)?;
    let mut paths = Vec::with_capacity(coords.len());
    for (idx, coord) in coords.iter().enumerate() {
        let bytes =
            snapshot_by_coordinate_predicate(prepared, |candidate| candidate == coord, coord)?;
        let safe_name = format!(
            "tool-{idx:02}-{}.jar",
            coord
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>()
        );
        let path = tools_dir.join(safe_name);
        if !path.is_file() {
            fs::write(&path, bytes)
                .wrap_err_with(|| format!("Failed to stage tool JAR {coord}"))?;
        }
        paths.push(path);
    }
    Ok(paths)
}

fn run_pinned_java_function(
    prepared: &PreparedNfrtInvocationInput,
    sdk: &mut NfrtToolSdk,
    function: &NfrtFunctionExport,
    classpath: &[PathBuf],
    vars: &BTreeMap<&str, String>,
    work_dir: &Path,
    cancellation: &CancellationToken,
) -> Result<()> {
    cancellation.bail_if_cancelled()?;
    sdk.recheck()?;
    prepared.recheck_java_trust()?;

    let mut command = Command::new(sdk.executable());
    command.current_dir(work_dir);
    prepared.host.configure_java_process(&mut command);
    if let Some(trust) = prepared.java_trust() {
        trust.apply_java(&mut command)?;
    }
    for name in &prepared.receipt().required_clean_environment_names {
        command.env_remove(name);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let _ = command.creation_flags(0x0800_0000);
    }
    apply_java4shell_mitigation_to_command(&mut command, &[], Some(&prepared.host));
    command.args(&function.jvm_args);
    if let Some(main_class) = &function.main_class {
        command
            .arg("-cp")
            .arg(env::join_paths(classpath)?)
            .arg(main_class);
    } else {
        ensure!(
            classpath.len() == 1,
            "NeoForm function '{}' without main_class requires a single fatjar, got {}",
            function.node,
            classpath.len()
        );
        command.arg("-jar").arg(&classpath[0]);
    }
    for arg in &function.args {
        let mut expanded = arg.clone();
        for (token, value) in vars {
            if expanded.contains(token) {
                expanded = expanded.replace(token, value);
            }
        }
        command.arg(expanded);
    }

    let log_path = work_dir.join(format!("{}.log", function.node));
    let log = fs::File::create(&log_path)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log));

    let mut child =
        OwnedChild(command.spawn().wrap_err_with(|| {
            format!("Failed to spawn binary NeoForm tool '{}'", function.node)
        })?);
    let started = Instant::now();
    loop {
        cancellation.bail_if_cancelled()?;
        if let Some(status) = child.0.try_wait()? {
            sdk.recheck()?;
            ensure!(
                status.success(),
                "Binary NeoForm tool '{}' failed ({status}): {}",
                function.node,
                fs::read_to_string(&log_path).unwrap_or_default()
            );
            return Ok(());
        }
        ensure!(
            started.elapsed() < Duration::from_mins(10),
            "Binary NeoForm tool '{}' exceeded 10-minute timeout",
            function.node
        );
        sleep(Duration::from_millis(25));
    }
}

fn snapshot_by_url<'a>(
    prepared: &'a PreparedNfrtInvocationInput,
    url: &str,
    label: &str,
) -> Result<&'a [u8]> {
    for (index, input) in prepared.receipt().inputs.iter().enumerate() {
        if input.exact_url.as_deref() == Some(url) {
            return Ok(prepared.snapshots()[index].as_ref());
        }
    }
    Err(eyre::eyre!(
        "Prepared NeoForm inputs missing {label} ({url})"
    ))
}

fn snapshot_by_coordinate_predicate<'a>(
    prepared: &'a PreparedNfrtInvocationInput,
    predicate: impl Fn(&str) -> bool,
    label: &str,
) -> Result<&'a [u8]> {
    for (index, input) in prepared.receipt().inputs.iter().enumerate() {
        if input.coordinate.as_deref().is_some_and(&predicate) {
            return Ok(prepared.snapshots()[index].as_ref());
        }
    }
    Err(eyre::eyre!("Prepared NeoForm inputs missing {label}"))
}

fn has_extension(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}
