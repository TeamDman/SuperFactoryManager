use eyre::Result;
use eyre::ensure;
use flate2::Compression;
use sfm_bytecode::AccessTransformerSet;
use sfm_bytecode::BinPatchBase;
use sfm_bytecode::BinPatchBundle;
use sfm_bytecode::ClassFile;
use sfm_bytecode::JarArchive;
use sfm_bytecode::MappingFile;
use sfm_bytecode::MappingMergeOptions;
use sfm_bytecode::extract_bundler_primary_jar;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::str::from_utf8;

const TOOLCHAIN_ROOT: &str = r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain";
const JAVA21_REL: &str =
    r"jbrsdk\installs\JetBrains-jbrsdk-21.0.11-windows-x64-b1163.116\bin\java.exe";

#[test]
fn bundler_extract_matches_installer_tools_byte_for_byte_on_1_21_1() -> Result<()> {
    let root = Path::new(TOOLCHAIN_ROOT);
    let java21 = root.join(JAVA21_REL);
    let installertools = root.join(
        r"maven\net\neoforged\installertools\installertools\2.1.2\installertools-2.1.2-fatjar.jar",
    );
    let server_jar = root.join(r"minecraft\versions\1.21.1\server.jar");
    if !java21.is_file() || !installertools.is_file() || !server_jar.is_file() {
        return Ok(());
    }

    let tmp = tempfile::tempdir()?;
    let ref_out = tmp.path().join("server-ref.jar");
    let output = Command::new(&java21)
        .arg("-jar")
        .arg(&installertools)
        .arg("--task")
        .arg("bundler_extract")
        .arg("--input")
        .arg(&server_jar)
        .arg("--output")
        .arg(&ref_out)
        .arg("--jar-only")
        .output()?;
    ensure!(
        output.status.success(),
        "InstallerTools bundler_extract failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let ref_bytes = fs::read(&ref_out)?;
    let rust_bytes = extract_bundler_primary_jar(&fs::read(&server_jar)?)?
        .ok_or_else(|| eyre::eyre!("Expected bundler server.jar for 1.21.1"))?;
    assert_eq!(
        rust_bytes, ref_bytes,
        "Rust bundler extract bytes diverged from InstallerTools"
    );
    Ok(())
}

fn has_ext(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn assert_mapping_parity(
    label: &str,
    rust_mapping: &MappingFile,
    ref_mapping: &MappingFile,
) -> Result<()> {
    assert_eq!(
        rust_mapping.packages, ref_mapping.packages,
        "Package mismatch for {label}"
    );
    assert_eq!(
        rust_mapping.classes.len(),
        ref_mapping.classes.len(),
        "Class count mismatch for {label}"
    );
    for (cls_name, ref_cls) in &ref_mapping.classes {
        let rust_cls = rust_mapping
            .classes
            .get(cls_name)
            .ok_or_else(|| eyre::eyre!("Missing class {cls_name} for {label}"))?;
        assert_eq!(
            rust_cls.mapped, ref_cls.mapped,
            "Class mapped mismatch for {label}:{cls_name}"
        );
        assert_eq!(
            rust_cls.fields, ref_cls.fields,
            "Field mismatch for {label}:{cls_name}"
        );
        assert_eq!(
            rust_cls.methods, ref_cls.methods,
            "Method mismatch for {label}:{cls_name}"
        );
    }
    Ok(())
}

#[test]
fn merge_mappings_matches_installer_tools_semantically_on_1_21_1_and_1_19_2() -> Result<()> {
    let root = Path::new(TOOLCHAIN_ROOT);
    let java21 = root.join(JAVA21_REL);
    let cases = [
        (
            "1.21.1",
            root.join(r"maven\net\neoforged\installertools\installertools\2.1.2\installertools-2.1.2-fatjar.jar"),
            root.join(r"maven\net\neoforged\neoform\1.21.1-20240808.144430\neoform-1.21.1-20240808.144430.zip"),
            root.join(r"minecraft\versions\1.21.1\client.txt"),
            true,
            true,
            true,
        ),
        (
            "1.19.2",
            root.join(r"maven\net\minecraftforge\installertools\1.3.2\installertools-1.3.2-fatjar.jar"),
            root.join(r"maven\de\oceanlabs\mcp\mcp_config\1.19.2-20220805.130853\mcp_config-1.19.2-20220805.130853.zip"),
            root.join(r"minecraft\versions\1.19.2\client.txt"),
            true,
            false,
            false,
        ),
    ];

    if !java21.is_file() {
        return Ok(());
    }

    for (label, installertools, config_zip, client_txt, classes, fields, methods) in cases {
        if !installertools.is_file() || !config_zip.is_file() || !client_txt.is_file() {
            continue;
        }
        let tmp = tempfile::tempdir()?;
        let config_archive = JarArchive::read_from_path(&config_zip)?;
        let joined_tsrg_bytes = config_archive
            .entries
            .iter()
            .find(|entry| entry.name == "config/joined.tsrg")
            .map(|entry| entry.bytes.as_slice())
            .ok_or_else(|| eyre::eyre!("Missing config/joined.tsrg in {label}"))?;
        let joined_path = tmp.path().join("joined.tsrg");
        fs::write(&joined_path, joined_tsrg_bytes)?;
        let ref_out = tmp.path().join("merged-ref.tsrg");

        let mut cmd = Command::new(&java21);
        cmd.arg("-jar")
            .arg(&installertools)
            .arg("--task")
            .arg("MERGE_MAPPING")
            .arg("--left")
            .arg(&joined_path)
            .arg("--right")
            .arg(&client_txt)
            .arg("--right-names")
            .arg("right,left");
        if classes {
            cmd.arg("--classes");
        }
        if fields {
            cmd.arg("--fields");
        }
        if methods {
            cmd.arg("--methods");
        }
        cmd.arg("--output").arg(&ref_out);
        let output = cmd.output()?;
        ensure!(
            output.status.success(),
            "InstallerTools MERGE_MAPPING failed for {label}: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        let ref_mapping = MappingFile::parse_tsrg(&fs::read_to_string(&ref_out)?)?;
        let left_mapping = MappingFile::parse_tsrg(from_utf8(joined_tsrg_bytes)?)?;
        let right_mapping =
            MappingFile::parse_proguard(&fs::read_to_string(&client_txt)?)?.reverse();
        let options = if fields && methods {
            MappingMergeOptions::classes_fields_methods()
        } else {
            MappingMergeOptions::classes_only()
        };
        let rust_mapping = left_mapping.merge_installer_tools(&right_mapping, options);

        assert_mapping_parity(label, &rust_mapping, &ref_mapping)?;
    }
    Ok(())
}

#[test]
fn neoforge_1_21_1_binary_first_pipeline_matches_cached_classes_jar() -> Result<()> {
    let root = Path::new(TOOLCHAIN_ROOT);
    let java21 = root.join(JAVA21_REL);
    let client_path = root.join(r"minecraft\versions\1.21.1\client.jar");
    let server_path = root.join(r"minecraft\versions\1.21.1\server.jar");
    let client_txt = root.join(r"minecraft\versions\1.21.1\client.txt");
    let version_json = root.join(r"minecraft\versions\1.21.1\version.json");
    let neoform_zip = root.join(
        r"maven\net\neoforged\neoform\1.21.1-20240808.144430\neoform-1.21.1-20240808.144430.zip",
    );
    let userdev_path =
        root.join(r"maven\net\neoforged\neoforge\21.1.206\neoforge-21.1.206-userdev.jar");
    let universal_path =
        root.join(r"maven\net\neoforged\neoforge\21.1.206\neoforge-21.1.206-universal.jar");
    let mergetool_jar =
        root.join(r"maven\net\neoforged\mergetool\2.0.3\mergetool-2.0.3-fatjar.jar");
    let art_jar =
        root.join(r"maven\net\neoforged\AutoRenamingTool\2.0.3\AutoRenamingTool-2.0.3-all.jar");
    let sfm_at_path = Path::new(
        r"D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection\platform\minecraft\projections\sfm-dev\mc-1.21.1\src\main\resources\META-INF\accesstransformer.cfg",
    );
    let cached_classes_path = root.join(
        r"local-dependencies-v1\neoform-sfm_development-native-inputs+1.21.1@1-windows-x86_64-jdk21-at\entry-6Ar4C9\classes.jar",
    );

    if !java21.is_file()
        || !client_path.is_file()
        || !server_path.is_file()
        || !client_txt.is_file()
        || !neoform_zip.is_file()
        || !userdev_path.is_file()
        || !universal_path.is_file()
        || !mergetool_jar.is_file()
        || !art_jar.is_file()
    {
        return Ok(());
    }

    let tmp = tempfile::tempdir()?;

    // 1. Rust extractServer
    let server_inner = extract_bundler_primary_jar(&fs::read(&server_path)?)?
        .ok_or_else(|| eyre::eyre!("Expected bundler server.jar"))?;

    // 2. Rust mergeMappings
    let neoform = JarArchive::read_from_path(&neoform_zip)?;
    let joined_tsrg = neoform
        .entries
        .iter()
        .find(|entry| entry.name == "config/joined.tsrg")
        .map(|entry| entry.bytes.as_slice())
        .ok_or_else(|| eyre::eyre!("Missing config/joined.tsrg"))?;
    let left_map = MappingFile::parse_tsrg(from_utf8(joined_tsrg)?)?;
    let right_map = MappingFile::parse_proguard(&fs::read_to_string(&client_txt)?)?.reverse();
    let merged_map =
        left_map.merge_installer_tools(&right_map, MappingMergeOptions::classes_fields_methods());
    let merged_map_path = tmp.path().join("merged.tsrg");
    fs::write(&merged_map_path, merged_map.write_tsrg2())?;

    // 3. Rust stripClient + stripServer (classes only)
    let stripped_client_path = tmp.path().join("strip-client.jar");
    write_stripped_classes(
        &JarArchive::read_from_path(&client_path)?,
        &stripped_client_path,
    )?;
    let stripped_server_path = tmp.path().join("strip-server.jar");
    write_stripped_classes(
        &JarArchive::read_from_bytes(&server_inner)?,
        &stripped_server_path,
    )?;

    // 4-5. Pinned MergeTool + AutoRenamingTool
    let renamed_jar_path = run_mergetool_and_art_1_21_1(
        &java21,
        &mergetool_jar,
        &art_jar,
        &stripped_client_path,
        &stripped_server_path,
        &merged_map_path,
        &version_json,
        &root.join("maven"),
        tmp.path(),
    )?;

    // 6. Fused Rust BinPatch + AT + overlay neoforge:universal
    let final_entries = apply_neoforge_patch_at_and_universal(
        &renamed_jar_path,
        &userdev_path,
        &universal_path,
        sfm_at_path,
    )?;

    if cached_classes_path.is_file() {
        assert_1_21_1_class_and_visibility_parity(&cached_classes_path, &final_entries)?;
    }
    Ok(())
}

fn write_stripped_classes(source: &JarArchive, output: &Path) -> Result<()> {
    let stripped = JarArchive {
        entries: source
            .entries
            .iter()
            .filter(|entry| has_ext(&entry.name, "class"))
            .cloned()
            .collect(),
    };
    stripped.write_to_path(output, Compression::none())
}

#[expect(
    clippy::too_many_arguments,
    reason = "Test helper passes explicit fixture paths for MergeTool and AutoRenamingTool."
)]
fn run_mergetool_and_art_1_21_1(
    java21: &Path,
    mergetool_jar: &Path,
    art_jar: &Path,
    stripped_client_path: &Path,
    stripped_server_path: &Path,
    merged_map_path: &Path,
    version_json: &Path,
    maven_root: &Path,
    tmp_dir: &Path,
) -> Result<PathBuf> {
    let merged_jar_path = tmp_dir.join("merged.jar");
    let merge_out = Command::new(java21)
        .arg("-jar")
        .arg(mergetool_jar)
        .arg("--client")
        .arg(stripped_client_path)
        .arg("--server")
        .arg(stripped_server_path)
        .arg("--ann")
        .arg("1.21.1")
        .arg("--output")
        .arg(&merged_jar_path)
        .arg("--inject")
        .arg("false")
        .output()?;
    ensure!(
        merge_out.status.success(),
        "MergeTool failed: {}",
        String::from_utf8_lossy(&merge_out.stderr)
    );

    let libs_cfg = tmp_dir.join("libraries.txt");
    let lib_paths = collect_version_json_libraries(version_json, maven_root)?;
    let mut cfg_text = String::new();
    for lib in &lib_paths {
        let _ = writeln!(cfg_text, "-e={}", lib.display());
    }
    fs::write(&libs_cfg, cfg_text)?;

    let renamed_jar_path = tmp_dir.join("renamed.jar");
    let art_out = Command::new(java21)
        .arg("-jar")
        .arg(art_jar)
        .arg("--input")
        .arg(&merged_jar_path)
        .arg("--output")
        .arg(&renamed_jar_path)
        .arg("--map")
        .arg(merged_map_path)
        .arg("--cfg")
        .arg(&libs_cfg)
        .arg("--ann-fix")
        .arg("--ids-fix")
        .arg("--src-fix")
        .arg("--record-fix")
        .arg("--unfinal-params")
        .output()?;
    ensure!(
        art_out.status.success(),
        "AutoRenamingTool failed: {}",
        String::from_utf8_lossy(&art_out.stderr)
    );
    Ok(renamed_jar_path)
}

fn apply_neoforge_patch_at_and_universal(
    renamed_jar_path: &Path,
    userdev_path: &Path,
    universal_path: &Path,
    sfm_at_path: &Path,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut mc_archive = JarArchive::read_from_path(renamed_jar_path)?;
    let userdev = JarArchive::read_from_path(userdev_path)?;
    let joined_lzma = userdev
        .entries
        .iter()
        .find(|entry| entry.name == "joined.lzma")
        .map(|entry| entry.bytes.as_slice())
        .ok_or_else(|| eyre::eyre!("Missing joined.lzma"))?;
    let bundle = BinPatchBundle::parse_lzma(joined_lzma)?;
    let patched = bundle.apply_to_archive(&mut mc_archive, BinPatchBase::Joined)?;
    assert!(
        patched > 100,
        "Expected >100 patched classes in 1.21.1, got {patched}"
    );

    let mut ats = AccessTransformerSet::new();
    for entry in &userdev.entries {
        if entry.name.starts_with("ats/") && has_ext(&entry.name, "cfg") {
            let text = String::from_utf8(entry.bytes.clone())?;
            ats.load_str(&text, &entry.name)?;
        }
    }
    if sfm_at_path.is_file() {
        ats.load_str(&fs::read_to_string(sfm_at_path)?, "sfm-at.cfg")?;
    }
    let transformed = ats.transform_archive(&mut mc_archive)?;
    assert!(
        transformed > 100,
        "Expected >100 AT-transformed classes in 1.21.1, got {transformed}"
    );

    let universal = JarArchive::read_from_path(universal_path)?;
    let mut final_entries: BTreeMap<String, Vec<u8>> = mc_archive
        .entries
        .into_iter()
        .map(|entry| (entry.name, entry.bytes))
        .collect();
    for entry in universal.entries {
        final_entries.insert(entry.name, entry.bytes);
    }
    Ok(final_entries)
}

fn assert_1_21_1_class_and_visibility_parity(
    cached_classes_path: &Path,
    final_entries: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let reference = JarArchive::read_from_path(cached_classes_path)?;
    let ref_classes: BTreeMap<String, Vec<u8>> = reference
        .entries
        .into_iter()
        .filter(|entry| has_ext(&entry.name, "class"))
        .map(|entry| (entry.name, entry.bytes))
        .collect();
    let mut missing = Vec::new();
    for name in ref_classes.keys() {
        if name == "mcp/client/Start.class" {
            continue;
        }
        if !final_entries.contains_key(name) {
            missing.push(name.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "Binary-first 1.21.1 JAR missing {} reference classes (first 10: {:?})",
        missing.len(),
        &missing[..missing.len().min(10)]
    );

    let mut visibility_diffs = Vec::new();
    for (name, ref_bytes) in &ref_classes {
        if name == "mcp/client/Start.class" {
            continue;
        }
        let Some(bin_bytes) = final_entries.get(name) else {
            continue;
        };
        let ref_cls = ClassFile::parse(ref_bytes)?;
        let bin_cls = ClassFile::parse(bin_bytes)?;
        if (ref_cls.access_flags & 0x0001) != 0 && (bin_cls.access_flags & 0x0001) == 0 {
            visibility_diffs.push(format!("{name}: class not public"));
        }
        if (ref_cls.access_flags & 0x0010) == 0 && (bin_cls.access_flags & 0x0010) != 0 {
            visibility_diffs.push(format!("{name}: class still final"));
        }
    }
    assert!(
        visibility_diffs.is_empty(),
        "Found {} class visibility discrepancies (first 10: {:?})",
        visibility_diffs.len(),
        &visibility_diffs[..visibility_diffs.len().min(10)]
    );
    Ok(())
}

fn collect_version_json_libraries(version_json: &Path, maven_root: &Path) -> Result<Vec<PathBuf>> {
    let text = fs::read_to_string(version_json)?;
    let mut found = BTreeSet::new();
    let needle = "\"path\": \"";
    let mut rest = text.as_str();
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        if let Some(end) = after.find('"') {
            let rel = &after[..end];
            if has_ext(rel, "jar") {
                let candidate = maven_root.join(rel.replace('/', "\\"));
                if candidate.is_file() {
                    found.insert(candidate);
                }
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    for extra in [
        r"com\google\code\findbugs\jsr305\3.0.2\jsr305-3.0.2.jar",
        r"ca\weblite\java-objc-bridge\1.1\java-objc-bridge-1.1.jar",
        r"net\neoforged\mergetool\2.0.3\mergetool-2.0.3-api.jar",
        r"org\jetbrains\annotations\24.1.0\annotations-24.1.0.jar",
    ] {
        let candidate = maven_root.join(extra);
        if candidate.is_file() {
            found.insert(candidate);
        }
    }
    Ok(found.into_iter().collect())
}
