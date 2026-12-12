use crate::ByteCursor;
use crate::ByteWriter;
use crate::ConstantEntry;
use crate::ConstantPool;
use eyre::Context as _;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;

/// Remaps JVMS §4.7.16 `RuntimeVisibleAnnotations` / `RuntimeInvisibleAnnotations` payloads.
///
/// # Errors
/// Returns an error if the annotation attribute payload is truncated or has invalid tags.
pub(crate) fn remap_annotations_attribute<M: AnnotationSymbolMapper>(
    info: &[u8],
    pool: &mut ConstantPool,
    mapper: &mut M,
) -> Result<Option<Vec<u8>>> {
    let mut cursor = ByteCursor::new(info);
    let mut writer = ByteWriter::with_capacity(info.len());
    let count = cursor.read_u16()?;
    writer.write_u16(count);
    let mut changed = false;
    for _ in 0..count {
        changed |= remap_annotation(&mut cursor, &mut writer, pool, mapper)?;
    }
    Ok(changed.then(|| writer.into_bytes()))
}

/// Remaps JVMS §4.7.18 `RuntimeVisibleParameterAnnotations` / `RuntimeInvisibleParameterAnnotations`.
///
/// # Errors
/// Returns an error if the parameter annotation attribute payload is malformed.
pub(crate) fn remap_parameter_annotations_attribute<M: AnnotationSymbolMapper>(
    info: &[u8],
    pool: &mut ConstantPool,
    mapper: &mut M,
) -> Result<Option<Vec<u8>>> {
    let mut cursor = ByteCursor::new(info);
    let mut writer = ByteWriter::with_capacity(info.len());
    let num_params = cursor.read_u8()?;
    writer.write_u8(num_params);
    let mut changed = false;
    for _ in 0..num_params {
        let count = cursor.read_u16()?;
        writer.write_u16(count);
        for _ in 0..count {
            changed |= remap_annotation(&mut cursor, &mut writer, pool, mapper)?;
        }
    }
    Ok(changed.then(|| writer.into_bytes()))
}

/// Remaps JVMS §4.7.20 `RuntimeVisibleTypeAnnotations` / `RuntimeInvisibleTypeAnnotations`.
///
/// # Errors
/// Returns an error if a `target_type` is unknown or the payload is truncated.
pub(crate) fn remap_type_annotations_attribute<M: AnnotationSymbolMapper>(
    info: &[u8],
    pool: &mut ConstantPool,
    mapper: &mut M,
) -> Result<Option<Vec<u8>>> {
    let mut cursor = ByteCursor::new(info);
    let mut writer = ByteWriter::with_capacity(info.len());
    let count = cursor.read_u16()?;
    writer.write_u16(count);
    let mut changed = false;
    for _ in 0..count {
        let target_type = cursor.read_u8()?;
        writer.write_u8(target_type);
        copy_target_info(target_type, &mut cursor, &mut writer)?;
        let path_len = cursor.read_u8()?;
        writer.write_u8(path_len);
        let path_bytes = cursor.read_bytes(usize::from(path_len) * 2)?;
        writer.write_bytes(path_bytes);
        changed |= remap_annotation(&mut cursor, &mut writer, pool, mapper)?;
    }
    Ok(changed.then(|| writer.into_bytes()))
}

/// Remaps JVMS §4.7.22 `AnnotationDefault` attribute payload.
///
/// # Errors
/// Returns an error if the element value payload is malformed.
pub(crate) fn remap_annotation_default_attribute<M: AnnotationSymbolMapper>(
    info: &[u8],
    pool: &mut ConstantPool,
    mapper: &mut M,
) -> Result<Option<Vec<u8>>> {
    let mut cursor = ByteCursor::new(info);
    let mut writer = ByteWriter::with_capacity(info.len());
    let changed = remap_element_value(&mut cursor, &mut writer, pool, mapper)?;
    Ok(changed.then(|| writer.into_bytes()))
}

pub(crate) trait AnnotationSymbolMapper {
    fn remap_descriptor(&self, desc: &str) -> String;
    fn remap_enum_const(&self, enum_descriptor: &str, const_name: &str) -> String;
    fn remap_annotation_element(&self, annotation_descriptor: &str, element_name: &str) -> String;
    fn remap_string_constant(&self, value: &str) -> Option<String>;
    fn intern_utf8(&mut self, pool: &mut ConstantPool, value: &str) -> Result<u16>;
}

fn remap_annotation<M: AnnotationSymbolMapper>(
    cursor: &mut ByteCursor<'_>,
    writer: &mut ByteWriter,
    pool: &mut ConstantPool,
    mapper: &mut M,
) -> Result<bool> {
    let orig_type_idx = cursor.read_u16()?;
    let orig_desc = pool.utf8_str(orig_type_idx).unwrap_or("").to_owned();
    let mapped_desc = mapper.remap_descriptor(&orig_desc);
    let mut changed = false;
    let out_type_idx = if mapped_desc == orig_desc {
        orig_type_idx
    } else {
        changed = true;
        mapper.intern_utf8(pool, &mapped_desc)?
    };
    writer.write_u16(out_type_idx);

    let pair_count = cursor.read_u16()?;
    writer.write_u16(pair_count);
    for _ in 0..pair_count {
        let name_idx = cursor.read_u16()?;
        let orig_name = pool.utf8_str(name_idx).unwrap_or("").to_owned();
        let mapped_name = mapper.remap_annotation_element(&orig_desc, &orig_name);
        let out_name_idx = if mapped_name == orig_name {
            name_idx
        } else {
            changed = true;
            mapper.intern_utf8(pool, &mapped_name)?
        };
        writer.write_u16(out_name_idx);
        changed |= remap_element_value(cursor, writer, pool, mapper)?;
    }
    Ok(changed)
}

fn remap_element_value<M: AnnotationSymbolMapper>(
    cursor: &mut ByteCursor<'_>,
    writer: &mut ByteWriter,
    pool: &mut ConstantPool,
    mapper: &mut M,
) -> Result<bool> {
    let tag = cursor.read_u8()?;
    writer.write_u8(tag);
    let mut changed = false;
    match tag {
        b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' => {
            writer.write_u16(cursor.read_u16()?);
        }
        b's' => {
            let idx = cursor.read_u16()?;
            let out_idx = if let Some(orig) = pool.utf8_str(idx).map(str::to_owned)
                && let Some(rewritten) = mapper.remap_string_constant(&orig)
                && rewritten != orig
            {
                changed = true;
                mapper.intern_utf8(pool, &rewritten)?
            } else {
                idx
            };
            writer.write_u16(out_idx);
        }
        b'e' => {
            let type_idx = cursor.read_u16()?;
            let const_idx = cursor.read_u16()?;
            let orig_type = pool.utf8_str(type_idx).unwrap_or("").to_owned();
            let orig_const = pool.utf8_str(const_idx).unwrap_or("").to_owned();
            let mapped_type = mapper.remap_descriptor(&orig_type);
            let mapped_const = mapper.remap_enum_const(&orig_type, &orig_const);
            let out_type = if mapped_type == orig_type {
                type_idx
            } else {
                changed = true;
                mapper.intern_utf8(pool, &mapped_type)?
            };
            let out_const = if mapped_const == orig_const {
                const_idx
            } else {
                changed = true;
                mapper.intern_utf8(pool, &mapped_const)?
            };
            writer.write_u16(out_type);
            writer.write_u16(out_const);
        }
        b'c' => {
            let class_idx = cursor.read_u16()?;
            let orig_desc = pool.utf8_str(class_idx).unwrap_or("").to_owned();
            let mapped_desc = mapper.remap_descriptor(&orig_desc);
            let out_idx = if mapped_desc == orig_desc {
                class_idx
            } else {
                changed = true;
                mapper.intern_utf8(pool, &mapped_desc)?
            };
            writer.write_u16(out_idx);
        }
        b'@' => {
            changed |= remap_annotation(cursor, writer, pool, mapper)?;
        }
        b'[' => {
            let count = cursor.read_u16()?;
            writer.write_u16(count);
            for _ in 0..count {
                changed |= remap_element_value(cursor, writer, pool, mapper)?;
            }
        }
        _ => return Err(eyre!("Unknown annotation element_value tag 0x{tag:02x}")),
    }
    Ok(changed)
}

fn copy_target_info(
    target_type: u8,
    cursor: &mut ByteCursor<'_>,
    writer: &mut ByteWriter,
) -> Result<()> {
    let fixed_len = match target_type {
        0x00 | 0x01 | 0x16 => 1,
        0x10 | 0x11 | 0x12 | 0x17 | 0x42..=0x46 => 2,
        0x13..=0x15 => 0,
        0x40 | 0x41 => {
            let table_len = cursor.read_u16()?;
            writer.write_u16(table_len);
            let raw = cursor.read_bytes(usize::from(table_len) * 6)?;
            writer.write_bytes(raw);
            return Ok(());
        }
        0x47..=0x4B => 3,
        _ => {
            return Err(eyre!(
                "Unknown TypeAnnotation target_type 0x{target_type:02x}"
            ));
        }
    };
    if fixed_len > 0 {
        writer.write_bytes(cursor.read_bytes(fixed_len)?);
    }
    Ok(())
}

/// Fast deduplicated constant-pool interner used during single-class remapping.
pub(crate) struct ConstantPoolInterner {
    utf8: BTreeMap<Vec<u8>, u16>,
    name_and_type: BTreeMap<(u16, u16), u16>,
}

impl ConstantPoolInterner {
    pub(crate) fn from_pool(pool: &ConstantPool) -> Self {
        let mut utf8 = BTreeMap::new();
        let mut name_and_type = BTreeMap::new();
        for (idx, entry) in pool.entries().iter().enumerate().skip(1) {
            let Ok(idx_u16) = u16::try_from(idx) else {
                break;
            };
            match entry {
                ConstantEntry::Utf8(bytes) => {
                    utf8.entry(bytes.clone()).or_insert(idx_u16);
                }
                ConstantEntry::NameAndType {
                    name_index,
                    descriptor_index,
                } => {
                    name_and_type
                        .entry((*name_index, *descriptor_index))
                        .or_insert(idx_u16);
                }
                _ => {}
            }
        }
        Self {
            utf8,
            name_and_type,
        }
    }

    pub(crate) fn intern_utf8(&mut self, pool: &mut ConstantPool, value: &str) -> Result<u16> {
        let key = value.as_bytes();
        if let Some(&existing) = self.utf8.get(key) {
            return Ok(existing);
        }
        let next = u16::try_from(pool.entries().len())
            .wrap_err("Constant pool overflow while interning UTF-8")?;
        pool.entries_mut().push(ConstantEntry::Utf8(key.to_vec()));
        self.utf8.insert(key.to_vec(), next);
        Ok(next)
    }

    pub(crate) fn intern_name_and_type(
        &mut self,
        pool: &mut ConstantPool,
        name_index: u16,
        descriptor_index: u16,
    ) -> Result<u16> {
        let key = (name_index, descriptor_index);
        if let Some(&existing) = self.name_and_type.get(&key) {
            return Ok(existing);
        }
        let next = u16::try_from(pool.entries().len())
            .wrap_err("Constant pool overflow while interning NameAndType")?;
        pool.entries_mut().push(ConstantEntry::NameAndType {
            name_index,
            descriptor_index,
        });
        self.name_and_type.insert(key, next);
        Ok(next)
    }

    pub(crate) fn append_string(&mut self, pool: &mut ConstantPool, value: &str) -> Result<u16> {
        let utf8_idx = self.intern_utf8(pool, value)?;
        let next = u16::try_from(pool.entries().len())
            .wrap_err("Constant pool overflow while appending String")?;
        pool.entries_mut().push(ConstantEntry::String {
            string_index: utf8_idx,
        });
        Ok(next)
    }
}
