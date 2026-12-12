use eyre::Result;
use eyre::eyre;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_bytecode::AccessTransformerSet;
use sfm_bytecode::AttributeInfo;
use sfm_bytecode::BinPatchBase;
use sfm_bytecode::BinPatchBundle;
use sfm_bytecode::BootstrapMethod;
use sfm_bytecode::ByteCursor;
use sfm_bytecode::BytecodeRemapper;
use sfm_bytecode::ClassFile;
use sfm_bytecode::ClassHierarchy;
use sfm_bytecode::ConstantEntry;
use sfm_bytecode::ConstantPool;
use sfm_bytecode::FieldInfo;
use sfm_bytecode::InnerClassEntry;
use sfm_bytecode::JarArchive;
use sfm_bytecode::JarEntry;
use sfm_bytecode::MappingFile;
use sfm_bytecode::MethodInfo;
use sfm_bytecode::RecordComponentInfo;
use sfm_bytecode::RemapperOptions;
use sfm_bytecode::instruction_length;
use sfm_bytecode::remap_generic_signature;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use std::time::Instant;

fn has_ext(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
}

#[derive(Debug, PartialEq, Eq)]
struct ClassSummary {
    this_class: String,
    super_class: String,
    interfaces: Vec<String>,
    access_flags: u16,
    fields: BTreeSet<(String, String, u16, Option<String>)>,
    methods: BTreeSet<(String, String, u16, Option<String>)>,
    has_record_attr: bool,
    record_components: Vec<(String, String)>,
}

fn summarize_class(bytes: &[u8]) -> Result<ClassSummary> {
    let class = ClassFile::parse(bytes)?;
    let pool = &class.constant_pool;
    let this_class = class.this_class_name().unwrap_or("").to_owned();
    let super_class = class.super_class_name().unwrap_or("").to_owned();
    let interfaces = class
        .interfaces
        .iter()
        .filter_map(|&idx| pool.class_name(idx).map(str::to_owned))
        .collect();

    let mut fields = BTreeSet::new();
    for field in &class.fields {
        let name = pool.utf8_str(field.name_index).unwrap_or("").to_owned();
        let desc = pool
            .utf8_str(field.descriptor_index)
            .unwrap_or("")
            .to_owned();
        let sig = extract_signature(pool, &field.attributes);
        fields.insert((name, desc, field.access_flags, sig));
    }

    let mut methods = BTreeSet::new();
    for method in &class.methods {
        let name = pool.utf8_str(method.name_index).unwrap_or("").to_owned();
        let desc = pool
            .utf8_str(method.descriptor_index)
            .unwrap_or("")
            .to_owned();
        let sig = extract_signature(pool, &method.attributes);
        methods.insert((name, desc, method.access_flags, sig));
    }

    let mut has_record_attr = false;
    let mut record_components = Vec::new();
    for attr in &class.attributes {
        if pool.utf8_str(attr.name_index) == Some("Record") {
            has_record_attr = true;
            for comp in RecordComponentInfo::parse_attribute(&attr.info)? {
                record_components.push((
                    pool.utf8_str(comp.name_index).unwrap_or("").to_owned(),
                    pool.utf8_str(comp.descriptor_index)
                        .unwrap_or("")
                        .to_owned(),
                ));
            }
        }
    }

    Ok(ClassSummary {
        this_class,
        super_class,
        interfaces,
        access_flags: class.access_flags,
        fields,
        methods,
        has_record_attr,
        record_components,
    })
}

fn extract_signature(pool: &ConstantPool, attrs: &[AttributeInfo]) -> Option<String> {
    for attr in attrs {
        if pool.utf8_str(attr.name_index) == Some("Signature") && attr.info.len() == 2 {
            let idx = u16::from_be_bytes([attr.info[0], attr.info[1]]);
            return pool.utf8_str(idx).map(str::to_owned);
        }
    }
    None
}

fn extract_live_member_refs(bytes: &[u8]) -> Result<BTreeSet<(String, String, String)>> {
    let class = ClassFile::parse(bytes)?;
    let pool = &class.constant_pool;
    let mut refs = BTreeSet::new();
    for method in &class.methods {
        for attr in &method.attributes {
            if pool.utf8_str(attr.name_index) != Some("Code") {
                continue;
            }
            let mut cursor = ByteCursor::new(&attr.info);
            let _max_stack = cursor.read_u16()?;
            let _max_locals = cursor.read_u16()?;
            let code_len = usize::try_from(cursor.read_u32()?)?;
            let code = cursor.read_bytes(code_len)?;
            let mut pc = 0_usize;
            while pc < code.len() {
                let opcode = code[pc];
                if matches!(opcode, 178..=185) && pc + 2 < code.len() {
                    let cp_idx = u16::from_be_bytes([code[pc + 1], code[pc + 2]]);
                    if let Some((owner, name, desc)) = pool.member_ref(cp_idx) {
                        refs.insert((owner.to_owned(), name.to_owned(), desc.to_owned()));
                    }
                }
                pc += instruction_length(code, pc)?;
            }
        }
    }
    Ok(refs)
}

fn parse_unique_srg_member_mappings(content: &str) -> BTreeMap<String, String> {
    let mut candidates: BTreeMap<String, Option<String>> = BTreeMap::new();
    for line in content.lines() {
        if (!line.starts_with('\t') && !line.starts_with(' '))
            || line.starts_with("\t\t")
            || line.starts_with("  ")
        {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let pair = match parts.as_slice() {
            [srg, named] | [srg, _, named] => Some((*srg, *named)),
            _ => None,
        };
        if let Some((srg, named)) = pair {
            let is_srg = srg
                .strip_prefix("f_")
                .or_else(|| srg.strip_prefix("m_"))
                .and_then(|rest| rest.strip_suffix('_'))
                .is_some_and(|digits| {
                    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
                });
            if !is_srg {
                continue;
            }
            match candidates.get_mut(srg) {
                Some(existing) if existing.as_deref() == Some(named) => {}
                Some(existing) => *existing = None,
                None => {
                    candidates.insert(srg.to_owned(), Some(named.to_owned()));
                }
            }
        }
    }
    candidates
        .into_iter()
        .filter_map(|(k, v)| v.map(|val| (k, val)))
        .collect()
}

fn first_dir_matching(parent: &Path, prefix: &str) -> Option<PathBuf> {
    for entry in fs::read_dir(parent).ok()?.flatten() {
        let name = entry.file_name();
        if let Some(text) = name.to_str()
            && text.starts_with(prefix)
            && entry.path().is_dir()
        {
            return Some(entry.path());
        }
    }
    None
}

fn assert_archive_symbolic_parity(
    label: &str,
    actual: &JarArchive,
    expected: &JarArchive,
    check_live_refs: bool,
    ignore_private_synthetic_methods: bool,
    elapsed_ms: u128,
) {
    let expected_classes: BTreeMap<&str, &[u8]> = expected
        .entries
        .iter()
        .filter(|e| has_ext(&e.name, "class"))
        .map(|e| (e.name.as_str(), e.bytes.as_slice()))
        .collect();
    let actual_classes: BTreeMap<&str, &[u8]> = actual
        .entries
        .iter()
        .filter(|e| has_ext(&e.name, "class"))
        .map(|e| (e.name.as_str(), e.bytes.as_slice()))
        .collect();

    assert_eq!(
        actual_classes.keys().collect::<Vec<_>>(),
        expected_classes.keys().collect::<Vec<_>>(),
        "{label}: class entry set diverged"
    );

    let diffs: Vec<String> = actual_classes
        .par_iter()
        .filter_map(|(&name, &actual_bytes)| {
            let expected_bytes = expected_classes[name];
            let mut actual_sum = match summarize_class(actual_bytes) {
                Ok(v) => v,
                Err(err) => return Some(format!("{name}: actual summarize failed: {err}")),
            };
            let mut expected_sum = match summarize_class(expected_bytes) {
                Ok(v) => v,
                Err(err) => return Some(format!("{name}: expected summarize failed: {err}")),
            };
            if ignore_private_synthetic_methods {
                actual_sum
                    .methods
                    .retain(|(_, _, flags, _)| (flags & 0x1002) != 0x1002);
                expected_sum
                    .methods
                    .retain(|(_, _, flags, _)| (flags & 0x1002) != 0x1002);
            }
            if actual_sum != expected_sum {
                return Some(format!(
                    "{name}: summary mismatch\n  actual={actual_sum:?}\n  expected={expected_sum:?}"
                ));
            }
            if check_live_refs {
                let actual_refs = match extract_live_member_refs(actual_bytes) {
                    Ok(v) => v,
                    Err(err) => return Some(format!("{name}: actual refs failed: {err}")),
                };
                let expected_refs = match extract_live_member_refs(expected_bytes) {
                    Ok(v) => v,
                    Err(err) => return Some(format!("{name}: expected refs failed: {err}")),
                };
                if actual_refs != expected_refs {
                    let only_actual: Vec<_> =
                        actual_refs.difference(&expected_refs).take(5).collect();
                    let only_expected: Vec<_> =
                        expected_refs.difference(&actual_refs).take(5).collect();
                    return Some(format!(
                        "{name}: live member refs mismatch\n  only_actual={only_actual:?}\n  only_expected={only_expected:?}"
                    ));
                }
            }
            None
        })
        .collect();

    assert!(
        diffs.is_empty(),
        "{label} had {} symbolic diffs across {} classes (first 10, elapsed={elapsed_ms}ms):\n{}",
        diffs.len(),
        actual_classes.len(),
        diffs
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn build_synthetic_record_class() -> Result<ClassFile> {
    let mut pool = ConstantPool::parse(&mut ByteCursor::new(&[0, 1]))?;
    *pool.entries_mut() = vec![
        ConstantEntry::Unusable,
        ConstantEntry::Utf8(b"pkg/MyRec".to_vec()),
        ConstantEntry::Class { name_index: 1 },
        ConstantEntry::Utf8(b"java/lang/Record".to_vec()),
        ConstantEntry::Class { name_index: 3 },
        ConstantEntry::Utf8(b"val".to_vec()),
        ConstantEntry::Utf8(b"I".to_vec()),
        ConstantEntry::String { string_index: 5 },
        ConstantEntry::Utf8(b"java/lang/runtime/ObjectMethods".to_vec()),
        ConstantEntry::Class { name_index: 8 },
        ConstantEntry::Utf8(b"bootstrap".to_vec()),
        ConstantEntry::Utf8(b"()V".to_vec()),
        ConstantEntry::NameAndType {
            name_index: 10,
            descriptor_index: 11,
        },
        ConstantEntry::Methodref {
            class_index: 9,
            name_and_type_index: 12,
        },
        ConstantEntry::MethodHandle {
            reference_kind: 6,
            reference_index: 13,
        },
        ConstantEntry::Utf8(b"BootstrapMethods".to_vec()),
        ConstantEntry::Utf8(b"SourceFile".to_vec()),
        ConstantEntry::Utf8(b"Old.java".to_vec()),
        ConstantEntry::Utf8(b"InnerClasses".to_vec()),
        ConstantEntry::Utf8(b"pkg/Outer".to_vec()),
        ConstantEntry::Class { name_index: 19 },
        ConstantEntry::Utf8(b"pkg/Outer$Inner".to_vec()),
        ConstantEntry::Class { name_index: 21 },
        ConstantEntry::Utf8(b"Inner".to_vec()),
    ];

    let bsm_bytes = BootstrapMethod::write_attribute(&[BootstrapMethod {
        bootstrap_method_ref: 14,
        bootstrap_arguments: vec![2, 7],
    }])?;
    let inner_bytes = InnerClassEntry::write_attribute(&[InnerClassEntry {
        inner_class_info_index: 22,
        outer_class_info_index: 20,
        inner_name_index: 23,
        inner_class_access_flags: 0x0009,
    }])?;

    Ok(ClassFile {
        minor_version: 0,
        major_version: 61,
        constant_pool: pool,
        access_flags: 0x0031,
        this_class: 2,
        super_class: 4,
        interfaces: vec![],
        fields: vec![FieldInfo {
            access_flags: 0x0011,
            name_index: 5,
            descriptor_index: 6,
            attributes: vec![],
        }],
        methods: vec![MethodInfo {
            access_flags: 0x0001,
            name_index: 5,
            descriptor_index: 11,
            attributes: vec![],
        }],
        attributes: vec![
            AttributeInfo {
                name_index: 15,
                info: bsm_bytes,
            },
            AttributeInfo {
                name_index: 16,
                info: 17_u16.to_be_bytes().to_vec(),
            },
            AttributeInfo {
                name_index: 18,
                info: inner_bytes,
            },
        ],
    })
}

fn assert_string_view_public(actual: &JarArchive) -> Result<()> {
    let find = |name: &str| -> Result<&[u8]> {
        actual
            .entries
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.bytes.as_slice())
            .ok_or_else(|| eyre!("Missing expected class {name}"))
    };
    let inner_cls = ClassFile::parse(find(
        "net/minecraft/client/gui/components/MultilineTextField$StringView.class",
    )?)?;
    assert_eq!(inner_cls.access_flags & 0x0007, 0x0001);

    let outer_cls = ClassFile::parse(find(
        "net/minecraft/client/gui/components/MultilineTextField.class",
    )?)?;
    let outer_ic = outer_cls
        .attributes
        .iter()
        .find(|a| outer_cls.constant_pool.utf8_str(a.name_index) == Some("InnerClasses"))
        .ok_or_else(|| eyre!("Missing MultilineTextField InnerClasses"))?;
    let ic_entries = InnerClassEntry::parse_attribute(&outer_ic.info)?;
    let sv_entry = ic_entries
        .iter()
        .find(|e| {
            outer_cls.constant_pool.class_name(e.inner_class_info_index)
                == Some("net/minecraft/client/gui/components/MultilineTextField$StringView")
        })
        .ok_or_else(|| eyre!("Missing StringView entry in MultilineTextField InnerClasses"))?;
    assert_eq!(sv_entry.inner_class_access_flags & 0x0007, 0x0001);
    Ok(())
}

fn assert_record_class_remapped(record_class: &ClassFile) -> Result<()> {
    assert_eq!(record_class.this_class_name(), Some("pkg/MappedRec"));
    assert_eq!(record_class.fields[0].access_flags, 0x0012);
    assert_eq!(
        record_class
            .constant_pool
            .utf8_str(record_class.fields[0].name_index),
        Some("mappedVal")
    );
    let ConstantEntry::String { string_index } = record_class.constant_pool.entries()[7] else {
        return Err(eyre!("Expected CONSTANT_String at slot 7"));
    };
    assert_eq!(
        record_class.constant_pool.utf8_str(string_index),
        Some("val")
    );
    let updated_bsm = record_class
        .attributes
        .iter()
        .find(|attr| {
            record_class.constant_pool.utf8_str(attr.name_index) == Some("BootstrapMethods")
        })
        .map(|attr| BootstrapMethod::parse_attribute(&attr.info))
        .transpose()?
        .ok_or_else(|| eyre!("Missing BootstrapMethods attribute"))?;
    let new_str_slot = updated_bsm[0].bootstrap_arguments[1];
    assert_ne!(new_str_slot, 7);
    let ConstantEntry::String {
        string_index: bsm_utf8,
    } = record_class.constant_pool.entries()[usize::from(new_str_slot)]
    else {
        return Err(eyre!("Expected CONSTANT_String at updated bsm arg"));
    };
    assert_eq!(
        record_class.constant_pool.utf8_str(bsm_utf8),
        Some("mappedVal")
    );
    let summary = summarize_class(&record_class.to_bytes()?)?;
    assert!(summary.has_record_attr);
    assert_eq!(
        summary.record_components,
        vec![("mappedVal".to_owned(), "I".to_owned())]
    );
    let src_attr = record_class
        .attributes
        .iter()
        .find(|a| record_class.constant_pool.utf8_str(a.name_index) == Some("SourceFile"))
        .ok_or_else(|| eyre!("Missing SourceFile"))?;
    let src_idx = u16::from_be_bytes([src_attr.info[0], src_attr.info[1]]);
    assert_eq!(
        record_class.constant_pool.utf8_str(src_idx),
        Some("MappedRec.java")
    );
    let ic_attr = record_class
        .attributes
        .iter()
        .find(|a| record_class.constant_pool.utf8_str(a.name_index) == Some("InnerClasses"))
        .ok_or_else(|| eyre!("Missing InnerClasses"))?;
    let ic_entries = InnerClassEntry::parse_attribute(&ic_attr.info)?;
    assert_eq!(
        record_class
            .constant_pool
            .utf8_str(ic_entries[0].inner_name_index),
        Some("MappedInner")
    );
    Ok(())
}

#[test]
fn synthetic_remapper_covers_generics_inheritance_records_and_non_aliasing() -> Result<()> {
    let tsrg = "\
tsrg2 left right
pkg/Parent pkg/MappedParent
\tf_1_ renamedField
\tm_1_ (Lpkg/Parent;)V renamedMethod
\tm_static_ ()V renamedStatic
pkg/Outer pkg/MappedOuter
pkg/Outer$Inner pkg/MappedOuter$MappedInner
pkg/MyRec pkg/MappedRec
\tval mappedVal
";
    let mapping = MappingFile::parse_tsrg(tsrg)?;
    let sig =
        "<T:Lpkg/Parent;>(Lpkg/Outer<TT;>.Inner<Lpkg/Parent;>;)Ljava/util/List<Lpkg/Outer$Inner;>;";
    assert_eq!(
        remap_generic_signature(sig, &mapping),
        "<T:Lpkg/MappedParent;>(Lpkg/MappedOuter<TT;>.MappedInner<Lpkg/MappedParent;>;)Ljava/util/List<Lpkg/MappedOuter$MappedInner;>;"
    );

    let mut record_class = build_synthetic_record_class()?;
    let mut hierarchy = ClassHierarchy::new();
    hierarchy.insert_parents("pkg/Child".to_owned(), vec!["pkg/Parent".to_owned()]);
    let remapper = BytecodeRemapper::new(
        &mapping,
        &hierarchy,
        RemapperOptions {
            fix_source_file: true,
            fix_records: true,
            strip_signatures: true,
            srg_member_constants: None,
        },
    );

    assert!(remapper.remap_class_file(&mut record_class)?);
    assert_record_class_remapped(&record_class)?;
    assert_eq!(
        remapper.remap_method_name("pkg/Child", "m_1_", "(Lpkg/Parent;)V", true),
        "renamedMethod"
    );
    assert_eq!(
        remapper.remap_declared_field_name("pkg/Child", "f_1_"),
        "f_1_"
    );
    assert_eq!(
        remapper.remap_field_name("pkg/Child", "f_1_"),
        "renamedField"
    );
    Ok(())
}

#[test]
fn real_forge_1_19_2_reobf_matches_specialsource_symbolically() -> Result<()> {
    let dev_jar_path = Path::new(
        r"D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection\platform\minecraft\projections\sfm-4.35.0\mc-1.19.2\build\sfm-native\project\dev.jar",
    );
    let expected_jar_path = Path::new(
        r"D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection\platform\minecraft\projections\sfm-4.35.0\mc-1.19.2\build\libs\sfm-4.35.0-release-20261211-v2.jar",
    );
    let forge_cache_root =
        Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\forge-preparation-v1\forge");
    let Some(entry_dir) = first_dir_matching(forge_cache_root, "mc-1.19.2-")
        .and_then(|d| first_dir_matching(&d, "entry-"))
    else {
        return Ok(());
    };
    let payload_dir = entry_dir.join("payload");
    let official_to_srg_path = payload_dir.join("official_to_srg.tsrg");
    let dev_compile_path = payload_dir.join("dev_compile.jar");
    if !dev_jar_path.is_file()
        || !expected_jar_path.is_file()
        || !official_to_srg_path.is_file()
        || !dev_compile_path.is_file()
    {
        return Ok(());
    }

    let started = Instant::now();
    let dev_archive = JarArchive::read_from_path(dev_jar_path)?;
    let mut mapping = MappingFile::parse_tsrg(&fs::read_to_string(&official_to_srg_path)?)?;
    let mixin_map_path = dev_jar_path
        .parent()
        .ok_or_else(|| eyre!("dev.jar has no parent"))?
        .join("compileJava-mappings.tsrg");
    if mixin_map_path.is_file() {
        let mixin_text = fs::read_to_string(&mixin_map_path)?;
        if !mixin_text.trim().is_empty() {
            mapping.merge_additive(&MappingFile::parse_tsrg(&mixin_text)?);
        }
    }

    let mut hierarchy = ClassHierarchy::new();
    hierarchy.resolve_from_jar_paths_for_archive(&dev_archive, &[dev_compile_path.as_path()])?;

    let remapper = BytecodeRemapper::new(&mapping, &hierarchy, RemapperOptions::default());
    let actual_archive = remapper.remap_archive(&dev_archive)?;
    let elapsed_ms = started.elapsed().as_millis();
    let expected_archive = JarArchive::read_from_path(expected_jar_path)?;
    assert_archive_symbolic_parity(
        "SFM 1.19.2 reobf",
        &actual_archive,
        &expected_archive,
        true,
        false,
        elapsed_ms,
    );
    Ok(())
}

#[test]
fn real_forge_1_19_2_fused_dev_compile_matches_fart() -> Result<()> {
    let mcp_root =
        Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\forge-preparation-v1\mcp");
    let forge_root =
        Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\forge-preparation-v1\forge");
    let userdev_path = Path::new(
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\minecraftforge\forge\1.19.2-43.4.0\forge-1.19.2-43.4.0-userdev.jar",
    );
    let universal_path = Path::new(
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\minecraftforge\forge\1.19.2-43.4.0\forge-1.19.2-43.4.0-universal.jar",
    );
    let project_at_path = Path::new(
        r"D:\Repos\Minecraft\SFM\worktrees\sfm-main-source-projection\platform\minecraft\projections\sfm-4.35.0\mc-1.19.2\src\main\resources\META-INF\accesstransformer.cfg",
    );
    let Some(mcp_entry) =
        first_dir_matching(mcp_root, "mc-1.19.2-").and_then(|d| first_dir_matching(&d, "entry-"))
    else {
        return Ok(());
    };
    let Some(forge_entry) =
        first_dir_matching(forge_root, "mc-1.19.2-").and_then(|d| first_dir_matching(&d, "entry-"))
    else {
        return Ok(());
    };

    let renamed_jar = mcp_entry.join("payload").join("renamed.jar");
    let expected_dev_compile = forge_entry.join("payload").join("dev_compile.jar");
    let srg_to_official_path = forge_entry.join("payload").join("srg_to_official.tsrg");
    if !renamed_jar.is_file()
        || !expected_dev_compile.is_file()
        || !srg_to_official_path.is_file()
        || !userdev_path.is_file()
        || !universal_path.is_file()
        || !project_at_path.is_file()
    {
        return Ok(());
    }

    let started = Instant::now();
    let mut patched = JarArchive::read_from_path(&renamed_jar)?;
    let userdev = JarArchive::read_from_path(userdev_path)?;
    let universal = JarArchive::read_from_path(universal_path)?;
    let lzma_bytes = userdev
        .entries
        .iter()
        .find(|e| e.name == "joined.lzma")
        .map(|e| e.bytes.as_slice())
        .ok_or_else(|| eyre!("Missing joined.lzma"))?;
    let bundle = BinPatchBundle::parse_lzma(lzma_bytes)?;
    let _patched_count = bundle.apply_to_archive(&mut patched, BinPatchBase::Joined)?;

    let mut merged_map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for src in [&patched, &universal] {
        for entry in &src.entries {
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
            ats.load_str(&String::from_utf8(entry.bytes.clone())?, &entry.name)?;
        }
    }
    ats.load_str(&fs::read_to_string(project_at_path)?, "project-at")?;
    ats.load_str(
        "public net.minecraft.client.gui.components.MultilineTextField$StringView\n",
        "inner-class-at",
    )?;
    let _transformed = ats.transform_archive(&mut merged)?;

    let mapping = MappingFile::parse_tsrg(&fs::read_to_string(&srg_to_official_path)?)?;
    let mut hierarchy = ClassHierarchy::new();
    hierarchy.add_archive(&merged)?;
    let remapper = BytecodeRemapper::new(
        &mapping,
        &hierarchy,
        RemapperOptions {
            fix_source_file: false,
            fix_records: true,
            strip_signatures: true,
            srg_member_constants: None,
        },
    );
    let actual = remapper.remap_archive(&merged)?;
    let elapsed_ms = started.elapsed().as_millis();

    assert_forge_dev_compile_signatures_and_params(&actual)?;

    let expected = JarArchive::read_from_path(&expected_dev_compile)?;
    assert_archive_symbolic_parity(
        "Forge 1.19.2 fused dev-compile",
        &actual,
        &expected,
        false,
        true,
        elapsed_ms,
    );
    assert_string_view_public(&actual)
}

fn assert_forge_dev_compile_signatures_and_params(actual: &JarArchive) -> Result<()> {
    assert!(
        !actual.entries.iter().any(|e| {
            e.name.eq_ignore_ascii_case("META-INF/FORGE.SF")
                || e.name.eq_ignore_ascii_case("META-INF/FORGE.RSA")
        }),
        "Remapped Forge dev-compile JAR must strip JAR signatures"
    );
    let slot_entry = actual
        .entries
        .iter()
        .find(|e| e.name == "net/minecraft/world/inventory/Slot.class")
        .ok_or_else(|| eyre!("Missing Slot.class in remapped Forge dev-compile JAR"))?;
    let slot_class = ClassFile::parse(&slot_entry.bytes)?;
    let mut slot_utf8: BTreeSet<&str> = BTreeSet::new();
    for entry in slot_class.constant_pool.entries() {
        if let ConstantEntry::Utf8(bytes) = entry
            && let Ok(text) = from_utf8(bytes)
        {
            slot_utf8.insert(text);
        }
    }
    for expected_param in ["pContainer", "pSlot", "pX", "pY"] {
        assert!(
            slot_utf8.contains(expected_param),
            "Slot.<init> parameter {expected_param} was not remapped"
        );
    }
    Ok(())
}

#[test]
fn real_forge_1_19_2_mekanism_deobf_matches_specialsource_and_srg_rewrite() -> Result<()> {
    let raw_mekanism = Path::new(
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\curse\maven\mekanism-268560\4644795\mekanism-268560-4644795.jar",
    );
    let deobf_root =
        Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\dependency-remap-v1");
    let forge_root =
        Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\forge-preparation-v1\forge");
    let mcp_root =
        Path::new(r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\forge-preparation-v1\mcp");
    let universal_path = Path::new(
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\maven\net\minecraftforge\forge\1.19.2-43.4.0\forge-1.19.2-43.4.0-universal.jar",
    );
    let Some(mek_entry) = first_dir_matching(
        deobf_root,
        "mc-1.19.2-x86_64-curse.maven+mekanism-268560+4644795",
    )
    .and_then(|d| first_dir_matching(&d, "entry-")) else {
        return Ok(());
    };
    let Some(forge_entry) =
        first_dir_matching(forge_root, "mc-1.19.2-").and_then(|d| first_dir_matching(&d, "entry-"))
    else {
        return Ok(());
    };
    let Some(mcp_entry) =
        first_dir_matching(mcp_root, "mc-1.19.2-").and_then(|d| first_dir_matching(&d, "entry-"))
    else {
        return Ok(());
    };

    let expected_jar = mek_entry.join("payload").join("remapped.jar");
    let srg_to_official_path = forge_entry.join("payload").join("srg_to_official.tsrg");
    let renamed_srg_jar = mcp_entry.join("payload").join("renamed.jar");
    if !raw_mekanism.is_file()
        || !expected_jar.is_file()
        || !srg_to_official_path.is_file()
        || !renamed_srg_jar.is_file()
        || !universal_path.is_file()
    {
        return Ok(());
    }

    let started = Instant::now();
    let tsrg_text = fs::read_to_string(&srg_to_official_path)?;
    let mapping = MappingFile::parse_tsrg(&tsrg_text)?;
    let srg_constants = parse_unique_srg_member_mappings(&tsrg_text);
    let input_archive = JarArchive::read_from_path(raw_mekanism)?;

    let mut hierarchy = ClassHierarchy::new();
    hierarchy.add_archive(&input_archive)?;
    hierarchy.add_jar_paths(&[renamed_srg_jar.as_path(), universal_path])?;

    let remapper = BytecodeRemapper::new(
        &mapping,
        &hierarchy,
        RemapperOptions {
            fix_source_file: false,
            fix_records: false,
            strip_signatures: true,
            srg_member_constants: Some(srg_constants),
        },
    );
    let actual = remapper.remap_archive(&input_archive)?;
    let elapsed_ms = started.elapsed().as_millis();
    let expected = JarArchive::read_from_path(&expected_jar)?;
    assert_archive_symbolic_parity(
        "Mekanism 1.19.2 deobf",
        &actual,
        &expected,
        true,
        false,
        elapsed_ms,
    );
    Ok(())
}
