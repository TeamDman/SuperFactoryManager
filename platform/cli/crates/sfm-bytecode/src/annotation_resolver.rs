use crate::ByteCursor;
use crate::ConstantEntry;
use crate::ConstantPool;
use blake3::Hasher;
use eyre::Result;

/// Hashes a JVM constant value by its resolved semantic payload rather than its
/// constant-pool index, so constant-pool renumbering never causes spurious ABI diffs.
pub(crate) fn hash_constant_value(hasher: &mut Hasher, pool: &ConstantPool, index: u16) {
    match pool.get(index) {
        Some(ConstantEntry::Utf8(bytes)) => {
            hash_tagged_bytes(hasher, b"utf8", bytes);
        }
        Some(ConstantEntry::Integer(bits)) => {
            hasher.update(b"int:");
            hasher.update(&bits.to_be_bytes());
        }
        Some(ConstantEntry::Float(bits)) => {
            hasher.update(b"flt:");
            hasher.update(&bits.to_be_bytes());
        }
        Some(ConstantEntry::Long(bits)) => {
            hasher.update(b"lng:");
            hasher.update(&bits.to_be_bytes());
        }
        Some(ConstantEntry::Double(bits)) => {
            hasher.update(b"dbl:");
            hasher.update(&bits.to_be_bytes());
        }
        Some(ConstantEntry::String { string_index }) => {
            hash_tagged_bytes(
                hasher,
                b"str",
                pool.utf8_bytes(*string_index).unwrap_or_default(),
            );
        }
        Some(ConstantEntry::Class { name_index }) => {
            hash_tagged_bytes(
                hasher,
                b"cls",
                pool.utf8_bytes(*name_index).unwrap_or_default(),
            );
        }
        _ => {
            hasher.update(b"raw:");
            hasher.update(&index.to_be_bytes());
        }
    }
}

pub(crate) fn hash_annotations_attribute(
    hasher: &mut Hasher,
    pool: &ConstantPool,
    info: &[u8],
) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let count = usize::from(cursor.read_u16()?);
    hasher.update(&u16::try_from(count).unwrap_or(u16::MAX).to_be_bytes());
    for _ in 0..count {
        hash_annotation(hasher, pool, &mut cursor)?;
    }
    Ok(())
}

pub(crate) fn hash_parameter_annotations_attribute(
    hasher: &mut Hasher,
    pool: &ConstantPool,
    info: &[u8],
) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let param_count = usize::from(cursor.read_u8()?);
    hasher.update(&[u8::try_from(param_count).unwrap_or(u8::MAX)]);
    for _ in 0..param_count {
        let count = usize::from(cursor.read_u16()?);
        hasher.update(&u16::try_from(count).unwrap_or(u16::MAX).to_be_bytes());
        for _ in 0..count {
            hash_annotation(hasher, pool, &mut cursor)?;
        }
    }
    Ok(())
}

pub(crate) fn hash_type_annotations_attribute(
    hasher: &mut Hasher,
    pool: &ConstantPool,
    info: &[u8],
) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let count = usize::from(cursor.read_u16()?);
    hasher.update(&u16::try_from(count).unwrap_or(u16::MAX).to_be_bytes());
    for _ in 0..count {
        hash_type_annotation_target(hasher, &mut cursor)?;
        let path_len = usize::from(cursor.read_u8()?);
        hasher.update(&[u8::try_from(path_len).unwrap_or(u8::MAX)]);
        hasher.update(cursor.read_bytes(path_len * 2)?);
        hash_annotation(hasher, pool, &mut cursor)?;
    }
    Ok(())
}

pub(crate) fn hash_element_value_attribute(
    hasher: &mut Hasher,
    pool: &ConstantPool,
    info: &[u8],
) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    hash_element_value(hasher, pool, &mut cursor)
}

fn hash_annotation(
    hasher: &mut Hasher,
    pool: &ConstantPool,
    cursor: &mut ByteCursor<'_>,
) -> Result<()> {
    let type_index = cursor.read_u16()?;
    hash_tagged_bytes(
        hasher,
        b"ann",
        pool.utf8_bytes(type_index).unwrap_or_default(),
    );
    let pair_count = usize::from(cursor.read_u16()?);
    hasher.update(&u16::try_from(pair_count).unwrap_or(u16::MAX).to_be_bytes());
    for _ in 0..pair_count {
        let name_index = cursor.read_u16()?;
        hash_tagged_bytes(
            hasher,
            b"key",
            pool.utf8_bytes(name_index).unwrap_or_default(),
        );
        hash_element_value(hasher, pool, cursor)?;
    }
    Ok(())
}

fn hash_element_value(
    hasher: &mut Hasher,
    pool: &ConstantPool,
    cursor: &mut ByteCursor<'_>,
) -> Result<()> {
    let tag = cursor.read_u8()?;
    hasher.update(&[tag]);
    match tag {
        b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b's' => {
            let const_value_index = cursor.read_u16()?;
            hash_constant_value(hasher, pool, const_value_index);
        }
        b'e' => {
            let type_name_index = cursor.read_u16()?;
            let const_name_index = cursor.read_u16()?;
            hash_tagged_bytes(
                hasher,
                b"et",
                pool.utf8_bytes(type_name_index).unwrap_or_default(),
            );
            hash_tagged_bytes(
                hasher,
                b"ec",
                pool.utf8_bytes(const_name_index).unwrap_or_default(),
            );
        }
        b'c' => {
            let class_info_index = cursor.read_u16()?;
            hash_tagged_bytes(
                hasher,
                b"ci",
                pool.utf8_bytes(class_info_index).unwrap_or_default(),
            );
        }
        b'@' => {
            hash_annotation(hasher, pool, cursor)?;
        }
        b'[' => {
            let num_values = usize::from(cursor.read_u16()?);
            hasher.update(&u16::try_from(num_values).unwrap_or(u16::MAX).to_be_bytes());
            for _ in 0..num_values {
                hash_element_value(hasher, pool, cursor)?;
            }
        }
        _ => {
            return Err(eyre::eyre!(
                "Unsupported JVM annotation element_value tag 0x{tag:02x}"
            ));
        }
    }
    Ok(())
}

fn hash_type_annotation_target(hasher: &mut Hasher, cursor: &mut ByteCursor<'_>) -> Result<()> {
    let target_type = cursor.read_u8()?;
    hasher.update(&[target_type]);
    match target_type {
        0x00 | 0x01 | 0x16 => {
            hasher.update(cursor.read_bytes(1)?);
        }
        0x10 | 0x11 | 0x12 | 0x17 | 0x42..=0x46 => {
            hasher.update(cursor.read_bytes(2)?);
        }
        0x13..=0x15 => {}
        0x40 | 0x41 => {
            let table_length = usize::from(cursor.read_u16()?);
            hasher.update(
                &u16::try_from(table_length)
                    .unwrap_or(u16::MAX)
                    .to_be_bytes(),
            );
            hasher.update(cursor.read_bytes(table_length * 6)?);
        }
        0x47..=0x4B => {
            hasher.update(cursor.read_bytes(3)?);
        }
        _ => {
            return Err(eyre::eyre!(
                "Unsupported JVM type_annotation target_type 0x{target_type:02x}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn hash_tagged_bytes(hasher: &mut Hasher, tag: &[u8], value: &[u8]) {
    hasher.update(tag);
    hasher.update(b":");
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value);
}
