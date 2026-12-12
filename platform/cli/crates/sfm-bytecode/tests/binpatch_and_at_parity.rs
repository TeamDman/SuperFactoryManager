use eyre::Result;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_bytecode::AccessModifier;
use sfm_bytecode::AccessTransformation;
use sfm_bytecode::AccessTransformerSet;
use sfm_bytecode::AttributeInfo;
use sfm_bytecode::BinPatchBase;
use sfm_bytecode::BinPatchBundle;
use sfm_bytecode::ByteCursor;
use sfm_bytecode::ClassFile;
use sfm_bytecode::ConstantEntry;
use sfm_bytecode::ConstantPool;
use sfm_bytecode::FieldInfo;
use sfm_bytecode::FinalState;
use sfm_bytecode::InnerClassEntry;
use sfm_bytecode::JarArchive;
use sfm_bytecode::MethodInfo;
use sfm_bytecode::OPCODE_INVOKESPECIAL;
use sfm_bytecode::OPCODE_INVOKEVIRTUAL;
use sfm_bytecode::adler32;
use sfm_bytecode::apply_gdiff;
use sfm_bytecode::extract_bundler_primary_jar;
use sfm_bytecode::validate_code_attribute;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn adler32_and_gdiff_match_standard_vectors() -> Result<()> {
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    assert_eq!(adler32(b""), 1);

    let base = b"hello world from minecraft bytecode";
    let mut patch = vec![0xD1, 0xFF, 0xD1, 0xFF, 0x04];
    // Copy "hello " (offset 0, len 6) using opcode 249 (u16 offset, u8 len)
    patch.push(249);
    patch.extend_from_slice(&0_u16.to_be_bytes());
    patch.push(6);
    // Insert "rust " (len 5)
    patch.push(5);
    patch.extend_from_slice(b"rust ");
    // Copy "bytecode" (offset 27, len 8) using opcode 252 (i32 offset, u8 len)
    patch.push(252);
    patch.extend_from_slice(&27_i32.to_be_bytes());
    patch.push(8);
    // EOF
    patch.push(0);

    let patched = apply_gdiff(base, &patch)?;
    assert_eq!(patched, b"hello rust bytecode");
    Ok(())
}

fn has_ext(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

fn synthetic_at_class() -> Result<ClassFile> {
    let mut pool = ConstantPool::parse(&mut ByteCursor::new(&[0, 1]))?;
    *pool.entries_mut() = vec![
        ConstantEntry::Unusable,
        ConstantEntry::Utf8(b"pkg/Outer".to_vec()),
        ConstantEntry::Class { name_index: 1 },
        ConstantEntry::Utf8(b"java/lang/Object".to_vec()),
        ConstantEntry::Class { name_index: 3 },
        ConstantEntry::Utf8(b"pkg/Outer$Inner".to_vec()),
        ConstantEntry::Class { name_index: 5 },
        ConstantEntry::Utf8(b"Inner".to_vec()),
        ConstantEntry::Utf8(b"InnerClasses".to_vec()),
        ConstantEntry::Utf8(b"secret".to_vec()),
        ConstantEntry::Utf8(b"I".to_vec()),
        ConstantEntry::Utf8(b"helper".to_vec()),
        ConstantEntry::Utf8(b"()V".to_vec()),
        ConstantEntry::Utf8(b"caller".to_vec()),
        ConstantEntry::Utf8(b"Code".to_vec()),
        ConstantEntry::NameAndType {
            name_index: 11,
            descriptor_index: 12,
        },
        ConstantEntry::Methodref {
            class_index: 2,
            name_and_type_index: 15,
        },
    ];
    let inner_attr = InnerClassEntry::write_attribute(&[InnerClassEntry {
        inner_class_info_index: 6,
        outer_class_info_index: 2,
        inner_name_index: 7,
        inner_class_access_flags: 0x0012,
    }])?;
    let mut code_info = Vec::new();
    code_info.extend_from_slice(&1_u16.to_be_bytes());
    code_info.extend_from_slice(&1_u16.to_be_bytes());
    code_info.extend_from_slice(&5_u32.to_be_bytes());
    code_info.extend_from_slice(&[0x2A, OPCODE_INVOKESPECIAL, 0x00, 0x10, 0xB1]);
    code_info.extend_from_slice(&0_u16.to_be_bytes());
    code_info.extend_from_slice(&0_u16.to_be_bytes());

    Ok(ClassFile {
        minor_version: 0,
        major_version: 61,
        constant_pool: pool,
        access_flags: 0x0030,
        this_class: 2,
        super_class: 4,
        interfaces: Vec::new(),
        fields: vec![FieldInfo {
            access_flags: 0x0012,
            name_index: 9,
            descriptor_index: 10,
            attributes: Vec::new(),
        }],
        methods: vec![
            MethodInfo {
                access_flags: 0x0002,
                name_index: 11,
                descriptor_index: 12,
                attributes: Vec::new(),
            },
            MethodInfo {
                access_flags: 0x0001,
                name_index: 13,
                descriptor_index: 12,
                attributes: vec![AttributeInfo {
                    name_index: 14,
                    info: code_info,
                }],
            },
        ],
        attributes: vec![AttributeInfo {
            name_index: 8,
            info: inner_attr,
        }],
    })
}

#[test]
fn access_transformer_widens_class_inner_field_method_and_rewrites_invokespecial() -> Result<()> {
    let mut class = synthetic_at_class()?;

    let mut ats = AccessTransformerSet::new();
    ats.load_str(
        "public-f pkg.Outer # widen class and drop final\n\
         public-f pkg.Outer$Inner\n\
         public-f pkg.Outer secret\n\
         protected pkg.Outer helper()V\n",
        "test.cfg",
    )?;

    assert!(ats.transform_class_file(&mut class)?);
    assert_eq!(class.access_flags, 0x0021); // public super (final removed)
    assert_eq!(class.fields[0].access_flags, 0x0001); // public (final removed)
    assert_eq!(class.methods[0].access_flags, 0x0004); // protected

    let updated_inners = InnerClassEntry::parse_attribute(&class.attributes[0].info)?;
    assert_eq!(updated_inners[0].inner_class_access_flags, 0x0001);

    let caller_code = &class.methods[1].attributes[0].info;
    assert_eq!(caller_code[9], OPCODE_INVOKEVIRTUAL);

    // Verify modifier widening never narrows and +f / -f merges to Conflict (leave).
    let make_final = AccessTransformation {
        modifier: AccessModifier::Protected,
        final_state: FinalState::MakeFinal,
    };
    let remove_final = AccessTransformation {
        modifier: AccessModifier::Public,
        final_state: FinalState::RemoveFinal,
    };
    let merged = make_final.merge(remove_final);
    assert_eq!(merged.modifier, AccessModifier::Public);
    assert_eq!(merged.final_state, FinalState::Conflict);
    assert_eq!(merged.apply_to_flags(0x0012), 0x0011); // public final preserved
    Ok(())
}

#[test]
fn real_lzma_patch_bundles_and_ats_parse_across_all_versions() -> Result<()> {
    let userdevs = [
        (
            r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\minecraftforge\forge\1.19.2-43.4.0\forge-1.19.2-43.4.0-userdev.jar",
            "joined.lzma",
        ),
        (
            r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\neoforged\neoforge\20.2.86\neoforge-20.2.86-userdev.jar",
            "joined.lzma",
        ),
        (
            r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\neoforged\neoforge\20.4.231\neoforge-20.4.231-userdev.jar",
            "joined.lzma",
        ),
        (
            r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\neoforged\neoforge\21.1.206\neoforge-21.1.206-userdev.jar",
            "joined.lzma",
        ),
        (
            r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\neoforged\neoforge\26.1.2.72\neoforge-26.1.2.72-userdev.jar",
            "patches.lzma",
        ),
    ];

    for (jar_path, patch_entry_name) in userdevs {
        let path = Path::new(jar_path);
        if !path.is_file() {
            continue;
        }
        let userdev = JarArchive::read_from_path(path)?;
        let patch_bytes = userdev
            .entries
            .iter()
            .find(|entry| entry.name == patch_entry_name)
            .map(|entry| entry.bytes.as_slice())
            .ok_or_else(|| eyre::eyre!("Missing {patch_entry_name} in {jar_path}"))?;
        let bundle = BinPatchBundle::parse_lzma(patch_bytes)?;
        assert!(
            !bundle.entries.is_empty(),
            "Expected non-empty binpatches in {jar_path}"
        );

        let mut ats = AccessTransformerSet::new();
        for entry in &userdev.entries {
            if entry.name.starts_with("ats/") && has_ext(&entry.name, "cfg") {
                let text = String::from_utf8(entry.bytes.clone())?;
                ats.load_str(&text, &entry.name)?;
            }
        }
        assert!(
            !ats.is_empty(),
            "Expected non-empty access transformers in {jar_path}"
        );
    }
    Ok(())
}

#[test]
fn real_server_bundlers_extract_and_all_minecraft_code_attributes_decode() -> Result<()> {
    let versions = ["1.19.2", "1.21.1", "26.1.2"];
    for version in versions {
        let base = Path::new(
            r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\minecraft\versions",
        )
        .join(version);
        let server_path = base.join("server.jar");
        if server_path.is_file() {
            let raw = fs::read(&server_path)?;
            let inner = extract_bundler_primary_jar(&raw)?
                .ok_or_else(|| eyre::eyre!("Expected bundler server.jar for {version}"))?;
            let server_jar = JarArchive::read_from_bytes(&inner)?;
            assert!(
                server_jar.entries.len() > 2000,
                "Expected >2000 entries in extracted server JAR for {version}"
            );
        }

        let client_path = base.join("client.jar");
        if client_path.is_file() {
            let client_jar = JarArchive::read_from_path(&client_path)?;
            let results: Vec<Result<usize>> = client_jar
                .entries
                .par_iter()
                .filter(|entry| has_ext(&entry.name, "class"))
                .map(|entry| {
                    let class = ClassFile::parse(&entry.bytes)?;
                    let mut total_insns = 0_usize;
                    for method in &class.methods {
                        for attr in &method.attributes {
                            if class.constant_pool.utf8_str(attr.name_index) == Some("Code") {
                                total_insns += validate_code_attribute(&attr.info)?;
                            }
                        }
                    }
                    Ok(total_insns)
                })
                .collect();
            let mut sum = 0_usize;
            for result in results {
                sum += result?;
            }
            assert!(sum > 100_000, "Expected >100k instructions in MC {version}");
        }
    }
    Ok(())
}

#[test]
fn neoforge_26_1_2_binary_first_pipeline_matches_cached_classes_jar() -> Result<()> {
    let toolchain = Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain");
    let client_path = toolchain.join(r"minecraft\versions\26.1.2\client.jar");
    let server_path = toolchain.join(r"minecraft\versions\26.1.2\server.jar");
    let installertools = toolchain.join(
        r"maven\net\neoforged\installertools\installertools\4.0.16\installertools-4.0.16-fatjar.jar",
    );
    let userdev_path =
        toolchain.join(r"maven\net\neoforged\neoforge\26.1.2.72\neoforge-26.1.2.72-userdev.jar");
    let universal_path =
        toolchain.join(r"maven\net\neoforged\neoforge\26.1.2.72\neoforge-26.1.2.72-universal.jar");
    let java25 =
        toolchain.join(r"jbrsdk\installs\JetBrains-jbrsdk-25.0.3-windows-x64-b480.61\bin\java.exe");
    let sfm_at_path = Path::new(
        r"D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection\platform\minecraft\projections\sfm-dev\mc-26.1.2\src\main\resources\META-INF\accesstransformer.cfg",
    );
    let cached_classes_path = toolchain.join(
        r"local-dependencies-v1\neoform-sfm_development-native-inputs+26.1.2@1-windows-x86_64-jdk25-at\entry-zGVjeL\classes.jar",
    );

    if !client_path.is_file()
        || !server_path.is_file()
        || !installertools.is_file()
        || !userdev_path.is_file()
        || !universal_path.is_file()
        || !java25.is_file()
    {
        return Ok(());
    }

    let tmp = tempfile::tempdir()?;
    let preprocessed_path = tmp.path().join("preprocessed.jar");
    let output = Command::new(&java25)
        .arg("-jar")
        .arg(&installertools)
        .arg("--task")
        .arg("PROCESS_MINECRAFT_JAR")
        .arg("--input")
        .arg(&client_path)
        .arg("--input")
        .arg(&server_path)
        .arg("--output")
        .arg(&preprocessed_path)
        .arg("--no-mod-manifest")
        .output()?;
    eyre::ensure!(
        output.status.success(),
        "PROCESS_MINECRAFT_JAR failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut archive = JarArchive::read_from_path(&preprocessed_path)?;
    let userdev = JarArchive::read_from_path(&userdev_path)?;
    let patch_bytes = userdev
        .entries
        .iter()
        .find(|entry| entry.name == "patches.lzma")
        .map(|entry| entry.bytes.as_slice())
        .ok_or_else(|| eyre::eyre!("Missing patches.lzma"))?;
    let bundle = BinPatchBundle::parse_lzma(patch_bytes)?;
    let applied = bundle.apply_to_archive(&mut archive, BinPatchBase::Joined)?;
    assert!(
        applied > 100,
        "Expected >100 patched entries in 26.1.2, got {applied}"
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
    let transformed = ats.transform_archive(&mut archive)?;
    assert!(
        transformed > 0,
        "Expected >0 AT-transformed classes in 26.1.2, got {transformed}"
    );

    let universal = JarArchive::read_from_path(&universal_path)?;
    let mut merged: BTreeMap<String, Vec<u8>> = archive
        .entries
        .into_iter()
        .map(|entry| (entry.name, entry.bytes))
        .collect();
    for entry in universal.entries {
        merged.insert(entry.name, entry.bytes);
    }

    if cached_classes_path.is_file() {
        assert_all_reference_classes_present(&cached_classes_path, &merged)?;
    }
    Ok(())
}

fn assert_all_reference_classes_present(
    cached_classes_path: &Path,
    merged: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let reference = JarArchive::read_from_path(cached_classes_path)?;
    let mut missing_from_binary = Vec::new();
    for entry in reference.entries {
        if has_ext(&entry.name, "class") && !merged.contains_key(&entry.name) {
            missing_from_binary.push(entry.name);
        }
    }
    assert!(
        missing_from_binary.is_empty(),
        "Binary-first 26.1.2 JAR missing {} reference classes (first 10: {:?})",
        missing_from_binary.len(),
        &missing_from_binary[..missing_from_binary.len().min(10)]
    );
    Ok(())
}
