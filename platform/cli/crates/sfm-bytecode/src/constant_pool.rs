use crate::ByteCursor;
use crate::ByteWriter;
use crate::ConstantEntry;
use eyre::Context as _;
use eyre::Result;
use eyre::bail;
use std::str::from_utf8;

/// Indexed JVM classfile constant pool (1-based; slot 0 is always [`ConstantEntry::Unusable`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantPool {
    entries: Vec<ConstantEntry>,
}

impl ConstantPool {
    /// Parses a constant pool from a JVM classfile stream positioned at `constant_pool_count`.
    ///
    /// # Errors
    /// Returns an error when the stream is truncated or contains an unknown constant tag.
    pub fn parse(cursor: &mut ByteCursor<'_>) -> Result<Self> {
        let count = usize::from(cursor.read_u16()?);
        if count == 0 {
            bail!("Invalid constant_pool_count 0");
        }
        let mut entries = Vec::with_capacity(count);
        entries.push(ConstantEntry::Unusable);

        let mut index = 1_usize;
        while index < count {
            let tag = cursor.read_u8()?;
            let entry = match tag {
                1 => {
                    let length = usize::from(cursor.read_u16()?);
                    ConstantEntry::Utf8(cursor.read_bytes(length)?.to_vec())
                }
                3 => ConstantEntry::Integer(cursor.read_u32()?),
                4 => ConstantEntry::Float(cursor.read_u32()?),
                5 => ConstantEntry::Long(cursor.read_u64()?),
                6 => ConstantEntry::Double(cursor.read_u64()?),
                7 => ConstantEntry::Class {
                    name_index: cursor.read_u16()?,
                },
                8 => ConstantEntry::String {
                    string_index: cursor.read_u16()?,
                },
                9 => ConstantEntry::Fieldref {
                    class_index: cursor.read_u16()?,
                    name_and_type_index: cursor.read_u16()?,
                },
                10 => ConstantEntry::Methodref {
                    class_index: cursor.read_u16()?,
                    name_and_type_index: cursor.read_u16()?,
                },
                11 => ConstantEntry::InterfaceMethodref {
                    class_index: cursor.read_u16()?,
                    name_and_type_index: cursor.read_u16()?,
                },
                12 => ConstantEntry::NameAndType {
                    name_index: cursor.read_u16()?,
                    descriptor_index: cursor.read_u16()?,
                },
                15 => ConstantEntry::MethodHandle {
                    reference_kind: cursor.read_u8()?,
                    reference_index: cursor.read_u16()?,
                },
                16 => ConstantEntry::MethodType {
                    descriptor_index: cursor.read_u16()?,
                },
                17 => ConstantEntry::Dynamic {
                    bootstrap_method_attr_index: cursor.read_u16()?,
                    name_and_type_index: cursor.read_u16()?,
                },
                18 => ConstantEntry::InvokeDynamic {
                    bootstrap_method_attr_index: cursor.read_u16()?,
                    name_and_type_index: cursor.read_u16()?,
                },
                19 => ConstantEntry::Module {
                    name_index: cursor.read_u16()?,
                },
                20 => ConstantEntry::Package {
                    name_index: cursor.read_u16()?,
                },
                _ => {
                    return Err(eyre::eyre!(
                        "Unsupported JVM constant pool tag {tag} at index {index}"
                    ));
                }
            };
            let two_slots = matches!(entry, ConstantEntry::Long(_) | ConstantEntry::Double(_));
            entries.push(entry);
            index += 1;
            if two_slots {
                if index >= count {
                    bail!(
                        "Two-slot constant at index {} exceeds constant_pool_count {count}",
                        index - 1
                    );
                }
                entries.push(ConstantEntry::Unusable);
                index += 1;
            }
        }

        Ok(Self { entries })
    }

    /// Serializes the constant pool back into big-endian JVM classfile format.
    ///
    /// # Errors
    /// Returns an error when entry counts or UTF-8 lengths exceed `u16::MAX`.
    pub fn write(&self, writer: &mut ByteWriter) -> Result<()> {
        writer.write_u16_len(self.entries.len(), "constant_pool")?;
        let mut index = 1_usize;
        while index < self.entries.len() {
            let two_slots = write_constant_entry(index, &self.entries[index], writer)?;
            index += if two_slots { 2 } else { 1 };
        }
        Ok(())
    }

    #[must_use]
    pub fn entries(&self) -> &[ConstantEntry] {
        &self.entries
    }

    #[must_use]
    pub fn entries_mut(&mut self) -> &mut Vec<ConstantEntry> {
        &mut self.entries
    }

    #[must_use]
    pub fn get(&self, index: u16) -> Option<&ConstantEntry> {
        self.entries.get(usize::from(index))
    }

    #[must_use]
    pub fn utf8_bytes(&self, index: u16) -> Option<&[u8]> {
        match self.get(index)? {
            ConstantEntry::Utf8(bytes) => Some(bytes.as_slice()),
            _ => None,
        }
    }

    #[must_use]
    pub fn utf8_str(&self, index: u16) -> Option<&str> {
        from_utf8(self.utf8_bytes(index)?).ok()
    }

    #[must_use]
    pub fn class_name(&self, index: u16) -> Option<&str> {
        let ConstantEntry::Class { name_index } = self.get(index)? else {
            return None;
        };
        self.utf8_str(*name_index)
    }

    #[must_use]
    pub fn name_and_type(&self, index: u16) -> Option<(&str, &str)> {
        let ConstantEntry::NameAndType {
            name_index,
            descriptor_index,
        } = self.get(index)?
        else {
            return None;
        };
        Some((
            self.utf8_str(*name_index)?,
            self.utf8_str(*descriptor_index)?,
        ))
    }

    #[must_use]
    pub fn member_ref(&self, index: u16) -> Option<(&str, &str, &str)> {
        let (class_index, name_and_type_index) = match self.get(index)? {
            ConstantEntry::Fieldref {
                class_index,
                name_and_type_index,
            }
            | ConstantEntry::Methodref {
                class_index,
                name_and_type_index,
            }
            | ConstantEntry::InterfaceMethodref {
                class_index,
                name_and_type_index,
            } => (*class_index, *name_and_type_index),
            _ => return None,
        };
        let owner = self.class_name(class_index)?;
        let (name, descriptor) = self.name_and_type(name_and_type_index)?;
        Some((owner, name, descriptor))
    }

    /// Appends a UTF-8 entry (or returns an existing identical entry's index).
    ///
    /// # Errors
    /// Returns an error if the constant pool overflows `u16::MAX`.
    pub fn intern_utf8(&mut self, value: &[u8]) -> Result<u16> {
        for (index, entry) in self.entries.iter().enumerate().skip(1) {
            if let ConstantEntry::Utf8(existing) = entry
                && existing.as_slice() == value
            {
                return u16::try_from(index).wrap_err("Constant pool index overflow");
            }
        }
        let index =
            u16::try_from(self.entries.len()).wrap_err("Constant pool exceeded u16::MAX")?;
        self.entries.push(ConstantEntry::Utf8(value.to_vec()));
        Ok(index)
    }

    /// Appends a `CONSTANT_Class` entry (or returns an existing identical entry's index).
    ///
    /// # Errors
    /// Returns an error if the constant pool overflows `u16::MAX`.
    pub fn intern_class(&mut self, internal_name: &str) -> Result<u16> {
        let name_index = self.intern_utf8(internal_name.as_bytes())?;
        for (index, entry) in self.entries.iter().enumerate().skip(1) {
            if let ConstantEntry::Class {
                name_index: existing,
            } = entry
                && *existing == name_index
            {
                return u16::try_from(index).wrap_err("Constant pool index overflow");
            }
        }
        let index =
            u16::try_from(self.entries.len()).wrap_err("Constant pool exceeded u16::MAX")?;
        self.entries.push(ConstantEntry::Class { name_index });
        Ok(index)
    }
}

fn write_constant_entry(
    index: usize,
    entry: &ConstantEntry,
    writer: &mut ByteWriter,
) -> Result<bool> {
    match entry {
        ConstantEntry::Unusable => {
            bail!("Unexpected Unusable constant pool entry at index {index}");
        }
        ConstantEntry::Utf8(bytes) => {
            writer.write_u8(1);
            writer.write_u16_len(bytes.len(), "CONSTANT_Utf8")?;
            writer.write_bytes(bytes);
        }
        ConstantEntry::Integer(bits) => write_u32_entry(writer, 3, *bits),
        ConstantEntry::Float(bits) => write_u32_entry(writer, 4, *bits),
        ConstantEntry::Long(bits) => {
            write_u64_entry(writer, 5, *bits);
            return Ok(true);
        }
        ConstantEntry::Double(bits) => {
            write_u64_entry(writer, 6, *bits);
            return Ok(true);
        }
        ConstantEntry::Class { name_index: idx } => write_u16_entry(writer, 7, *idx),
        ConstantEntry::String { string_index: idx } => write_u16_entry(writer, 8, *idx),
        ConstantEntry::Fieldref {
            class_index: a,
            name_and_type_index: b,
        } => write_u16_pair_entry(writer, 9, *a, *b),
        ConstantEntry::Methodref {
            class_index: a,
            name_and_type_index: b,
        } => write_u16_pair_entry(writer, 10, *a, *b),
        ConstantEntry::InterfaceMethodref {
            class_index: a,
            name_and_type_index: b,
        } => write_u16_pair_entry(writer, 11, *a, *b),
        ConstantEntry::NameAndType {
            name_index: a,
            descriptor_index: b,
        } => write_u16_pair_entry(writer, 12, *a, *b),
        ConstantEntry::MethodHandle {
            reference_kind,
            reference_index,
        } => {
            writer.write_u8(15);
            writer.write_u8(*reference_kind);
            writer.write_u16(*reference_index);
        }
        ConstantEntry::MethodType {
            descriptor_index: idx,
        } => write_u16_entry(writer, 16, *idx),
        ConstantEntry::Dynamic {
            bootstrap_method_attr_index: a,
            name_and_type_index: b,
        } => write_u16_pair_entry(writer, 17, *a, *b),
        ConstantEntry::InvokeDynamic {
            bootstrap_method_attr_index: a,
            name_and_type_index: b,
        } => write_u16_pair_entry(writer, 18, *a, *b),
        ConstantEntry::Module { name_index: idx } => write_u16_entry(writer, 19, *idx),
        ConstantEntry::Package { name_index: idx } => write_u16_entry(writer, 20, *idx),
    }
    Ok(false)
}

fn write_u16_entry(writer: &mut ByteWriter, tag: u8, value: u16) {
    writer.write_u8(tag);
    writer.write_u16(value);
}

fn write_u16_pair_entry(writer: &mut ByteWriter, tag: u8, first: u16, second: u16) {
    writer.write_u8(tag);
    writer.write_u16(first);
    writer.write_u16(second);
}

fn write_u32_entry(writer: &mut ByteWriter, tag: u8, value: u32) {
    writer.write_u8(tag);
    writer.write_u32(value);
}

fn write_u64_entry(writer: &mut ByteWriter, tag: u8, value: u64) {
    writer.write_u8(tag);
    writer.write_u64(value);
}
