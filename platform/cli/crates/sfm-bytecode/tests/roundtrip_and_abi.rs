use eyre::Result;
use flate2::Compression;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use sfm_bytecode::AttributeInfo;
use sfm_bytecode::ByteWriter;
use sfm_bytecode::ClassAbi;
use sfm_bytecode::ClassFile;
use sfm_bytecode::ConstantEntry;
use sfm_bytecode::ConstantPool;
use sfm_bytecode::FieldInfo;
use sfm_bytecode::JarArchive;
use sfm_bytecode::JarEntry;
use sfm_bytecode::MethodInfo;
use std::path::Path;
use std::time::Instant;

fn make_synthetic_class(
    extra_utf8_prefix: bool,
    method_body: &[u8],
    constant_int: u32,
    public_method_desc: &str,
    private_method_name: &str,
) -> Result<Vec<u8>> {
    let mut entries = vec![ConstantEntry::Unusable];
    if extra_utf8_prefix {
        // Shifts every subsequent constant pool index by +1 to simulate body edits
        // that add literals and renumber the constant pool.
        entries.push(ConstantEntry::Utf8(b"body_literal_shift".to_vec()));
    }
    let idx = |offset: u16| -> u16 { u16::from(extra_utf8_prefix) + 1 + offset };

    entries.push(ConstantEntry::Utf8(b"ca/teamdman/sfm/Sample".to_vec())); // 0
    entries.push(ConstantEntry::Class { name_index: idx(0) }); // 1
    entries.push(ConstantEntry::Utf8(b"java/lang/Object".to_vec())); // 2
    entries.push(ConstantEntry::Class { name_index: idx(2) }); // 3
    entries.push(ConstantEntry::Utf8(b"VALUE".to_vec())); // 4
    entries.push(ConstantEntry::Utf8(b"I".to_vec())); // 5
    entries.push(ConstantEntry::Utf8(b"ConstantValue".to_vec())); // 6
    entries.push(ConstantEntry::Integer(constant_int)); // 7
    entries.push(ConstantEntry::Utf8(b"compute".to_vec())); // 8
    entries.push(ConstantEntry::Utf8(public_method_desc.as_bytes().to_vec())); // 9
    entries.push(ConstantEntry::Utf8(b"Code".to_vec())); // 10
    entries.push(ConstantEntry::Utf8(private_method_name.as_bytes().to_vec())); // 11
    entries.push(ConstantEntry::Utf8(b"()V".to_vec())); // 12
    entries.push(ConstantEntry::Utf8(b"ca/teamdman/sfm/Dep".to_vec())); // 13
    entries.push(ConstantEntry::Class {
        name_index: idx(13),
    }); // 14

    let mut cp_bytes = ByteWriter::with_capacity(256);
    cp_bytes.write_u32(0xCAFE_BABE);
    cp_bytes.write_u16(0);
    cp_bytes.write_u16(61); // Java 17
    let mut temp_pool = ConstantPool::parse(&mut sfm_bytecode::ByteCursor::new(&[0, 1]))?;
    *temp_pool.entries_mut() = entries;
    let class = ClassFile {
        minor_version: 0,
        major_version: 61,
        constant_pool: temp_pool,
        access_flags: 0x0021, // public super
        this_class: idx(1),
        super_class: idx(3),
        interfaces: Vec::new(),
        fields: vec![FieldInfo {
            access_flags: 0x0019, // public static final
            name_index: idx(4),
            descriptor_index: idx(5),
            attributes: vec![AttributeInfo {
                name_index: idx(6),
                info: idx(7).to_be_bytes().to_vec(),
            }],
        }],
        methods: vec![
            MethodInfo {
                access_flags: 0x0001, // public
                name_index: idx(8),
                descriptor_index: idx(9),
                attributes: vec![AttributeInfo {
                    name_index: idx(10),
                    info: method_body.to_vec(),
                }],
            },
            MethodInfo {
                access_flags: 0x0002, // private
                name_index: idx(11),
                descriptor_index: idx(12),
                attributes: Vec::new(),
            },
        ],
        attributes: Vec::new(),
    };
    class.to_bytes()
}

#[test]
fn class_file_round_trips_and_abi_ignores_body_cp_renumbering_and_privates() -> Result<()> {
    let baseline_bytes = make_synthetic_class(false, b"body-v1", 42, "(I)I", "helperA")?;
    let parsed = ClassFile::parse(&baseline_bytes)?;
    assert_eq!(parsed.to_bytes()?, baseline_bytes);
    assert_eq!(parsed.this_class_name(), Some("ca/teamdman/sfm/Sample"));
    assert_eq!(parsed.super_class_name(), Some("java/lang/Object"));
    assert!(
        parsed
            .referenced_internal_classes()
            .contains("ca/teamdman/sfm/Dep")
    );

    let baseline_abi = ClassAbi::from_bytes(&baseline_bytes)?;

    // Method body change + constant pool index shift + private helper rename must keep identical ABI.
    let body_edited =
        make_synthetic_class(true, b"totally-different-bytecode", 42, "(I)I", "helperB")?;
    let body_edited_abi = ClassAbi::from_bytes(&body_edited)?;
    assert_eq!(baseline_abi.abi_hash, body_edited_abi.abi_hash);

    // Changing a compile-time `static final` constant value MUST change ABI hash.
    let const_changed = make_synthetic_class(false, b"body-v1", 43, "(I)I", "helperA")?;
    assert_ne!(
        baseline_abi.abi_hash,
        ClassAbi::from_bytes(&const_changed)?.abi_hash
    );

    // Changing a public method signature MUST change ABI hash.
    let sig_changed = make_synthetic_class(false, b"body-v1", 42, "(J)J", "helperA")?;
    assert_ne!(
        baseline_abi.abi_hash,
        ClassAbi::from_bytes(&sig_changed)?.abi_hash
    );

    Ok(())
}

#[test]
fn jar_archive_parallel_write_and_read_round_trips_deterministically() -> Result<()> {
    let entries = vec![
        JarEntry {
            name: "META-INF/MANIFEST.MF".to_owned(),
            bytes: b"Manifest-Version: 1.0\r\n\r\n".to_vec(),
        },
        JarEntry {
            name: "ca/teamdman/sfm/Sample.class".to_owned(),
            bytes: make_synthetic_class(false, &[0xAB; 512], 7, "()V", "priv")?,
        },
        JarEntry {
            name: "empty.txt".to_owned(),
            bytes: Vec::new(),
        },
    ];
    let archive = JarArchive { entries };
    let first = archive.write_to_bytes(Compression::fast())?;
    let second = archive.write_to_bytes(Compression::fast())?;
    assert_eq!(first, second, "parallel ZIP writer must be deterministic");

    let decoded = JarArchive::read_from_bytes(&first)?;
    assert_eq!(decoded, archive);
    Ok(())
}

#[test]
fn local_minecraft_and_sfm_jars_round_trip_bit_identically() -> Result<()> {
    let candidates = [
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\minecraft\versions\1.19.2\client.jar",
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\minecraft\versions\1.21.1\client.jar",
        r"D:\Repos\Minecraft\SFM\sfm-toolchain-data-dir\minecraft-toolchain\minecraft\versions\26.1.2\client.jar",
    ];
    for candidate in candidates {
        let path = Path::new(candidate);
        if !path.is_file() {
            continue;
        }
        let started = Instant::now();
        let jar = JarArchive::read_from_path(path)?;
        let class_entries: Vec<&JarEntry> = jar
            .entries
            .iter()
            .filter(|entry| {
                Path::new(&entry.name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("class"))
            })
            .collect();
        let count = class_entries.len();
        assert!(count > 0);
        let results: Vec<Result<()>> = class_entries
            .par_iter()
            .map(|entry| {
                let parsed = ClassFile::parse(&entry.bytes)?;
                let reserialized = parsed.to_bytes()?;
                eyre::ensure!(
                    reserialized == entry.bytes,
                    "Byte mismatch round-tripping {} in {}",
                    entry.name,
                    path.display()
                );
                let _abi = ClassAbi::from_class_file(&parsed);
                Ok(())
            })
            .collect();
        for result in results {
            result?;
        }
        assert!(started.elapsed().as_secs() < 15);
    }
    Ok(())
}
