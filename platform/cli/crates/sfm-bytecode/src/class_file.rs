use crate::AttributeInfo;
use crate::ByteCursor;
use crate::ByteWriter;
use crate::ConstantEntry;
use crate::ConstantPool;
use crate::FieldInfo;
use crate::MethodInfo;
use eyre::Result;
use eyre::bail;
use std::collections::BTreeSet;

const CLASS_MAGIC: u32 = 0xCAFE_BABE;

/// Lossless parsed representation of a JVM `.class` file (Java 8–25, versions 52–69).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassFile {
    pub minor_version: u16,
    pub major_version: u16,
    pub constant_pool: ConstantPool,
    pub access_flags: u16,
    pub this_class: u16,
    pub super_class: u16,
    pub interfaces: Vec<u16>,
    pub fields: Vec<FieldInfo>,
    pub methods: Vec<MethodInfo>,
    pub attributes: Vec<AttributeInfo>,
}

impl ClassFile {
    /// Parses a complete JVM classfile from raw bytes.
    ///
    /// # Errors
    /// Returns an error when the magic number is invalid, any section is truncated,
    /// or trailing bytes remain after the class attributes.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut cursor = ByteCursor::new(bytes);
        let magic = cursor.read_u32()?;
        if magic != CLASS_MAGIC {
            bail!("Invalid JVM classfile magic: 0x{magic:08x}");
        }
        let minor_version = cursor.read_u16()?;
        let major_version = cursor.read_u16()?;
        let constant_pool = ConstantPool::parse(&mut cursor)?;
        let access_flags = cursor.read_u16()?;
        let this_class = cursor.read_u16()?;
        let super_class = cursor.read_u16()?;

        let interface_count = usize::from(cursor.read_u16()?);
        let mut interfaces = Vec::with_capacity(interface_count);
        for _ in 0..interface_count {
            interfaces.push(cursor.read_u16()?);
        }

        let fields = FieldInfo::parse_list(&mut cursor)?;
        let methods = MethodInfo::parse_list(&mut cursor)?;
        let attributes = AttributeInfo::parse_list(&mut cursor)?;

        if cursor.remaining() != 0 {
            bail!(
                "Trailing {} byte(s) after JVM classfile attributes",
                cursor.remaining()
            );
        }

        Ok(Self {
            minor_version,
            major_version,
            constant_pool,
            access_flags,
            this_class,
            super_class,
            interfaces,
            fields,
            methods,
            attributes,
        })
    }

    /// Serializes this classfile back to JVM `.class` bytes.
    ///
    /// For an unmodified `ClassFile::parse(bytes)`, `to_bytes()` reproduces `bytes` bit-for-bit.
    ///
    /// # Errors
    /// Returns an error if any table count or attribute length overflows JVM limits.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = ByteWriter::with_capacity(1024);
        writer.write_u32(CLASS_MAGIC);
        writer.write_u16(self.minor_version);
        writer.write_u16(self.major_version);
        self.constant_pool.write(&mut writer)?;
        writer.write_u16(self.access_flags);
        writer.write_u16(self.this_class);
        writer.write_u16(self.super_class);
        writer.write_u16_len(self.interfaces.len(), "interfaces")?;
        for &interface in &self.interfaces {
            writer.write_u16(interface);
        }
        FieldInfo::write_list(&self.fields, &mut writer)?;
        MethodInfo::write_list(&self.methods, &mut writer)?;
        AttributeInfo::write_list(&self.attributes, &mut writer)?;
        Ok(writer.into_bytes())
    }

    #[must_use]
    pub fn this_class_name(&self) -> Option<&str> {
        self.constant_pool.class_name(self.this_class)
    }

    #[must_use]
    pub fn super_class_name(&self) -> Option<&str> {
        if self.super_class == 0 {
            None
        } else {
            self.constant_pool.class_name(self.super_class)
        }
    }

    #[must_use]
    pub fn interface_names(&self) -> Vec<&str> {
        self.interfaces
            .iter()
            .filter_map(|&index| self.constant_pool.class_name(index))
            .collect()
    }

    /// Returns the `SourceFile` attribute value (e.g. `"Foo.java"`), if present.
    #[must_use]
    pub fn source_file(&self) -> Option<&str> {
        for attribute in &self.attributes {
            if self.constant_pool.utf8_str(attribute.name_index) == Some("SourceFile")
                && attribute.info.len() == 2
            {
                let index = u16::from_be_bytes([attribute.info[0], attribute.info[1]]);
                return self.constant_pool.utf8_str(index);
            }
        }
        None
    }

    /// Collects all internal JVM class names (`pkg/Class`) referenced by this classfile's
    /// constant pool, field/method descriptors, and generic signatures.
    #[must_use]
    pub fn referenced_internal_classes(&self) -> BTreeSet<String> {
        let mut referenced = BTreeSet::new();
        let own = self.this_class_name();

        for entry in self.constant_pool.entries() {
            match entry {
                ConstantEntry::Class { name_index } => {
                    if let Some(name) = self.constant_pool.utf8_str(*name_index) {
                        record_class_or_array(name, own, &mut referenced);
                    }
                }
                ConstantEntry::NameAndType {
                    descriptor_index, ..
                }
                | ConstantEntry::MethodType { descriptor_index } => {
                    if let Some(descriptor) = self.constant_pool.utf8_str(*descriptor_index) {
                        extract_descriptor_classes(descriptor, own, &mut referenced);
                    }
                }
                _ => {}
            }
        }

        for field in &self.fields {
            if let Some(descriptor) = self.constant_pool.utf8_str(field.descriptor_index) {
                extract_descriptor_classes(descriptor, own, &mut referenced);
            }
            extract_attribute_classes(&self.constant_pool, &field.attributes, own, &mut referenced);
        }
        for method in &self.methods {
            if let Some(descriptor) = self.constant_pool.utf8_str(method.descriptor_index) {
                extract_descriptor_classes(descriptor, own, &mut referenced);
            }
            extract_attribute_classes(
                &self.constant_pool,
                &method.attributes,
                own,
                &mut referenced,
            );
        }
        extract_attribute_classes(&self.constant_pool, &self.attributes, own, &mut referenced);

        referenced
    }
}

fn record_class_or_array(name: &str, own: Option<&str>, out: &mut BTreeSet<String>) {
    if name.starts_with('[') {
        extract_descriptor_classes(name, own, out);
    } else if !name.is_empty() && Some(name) != own {
        out.insert(name.to_owned());
    }
}

pub(crate) fn extract_descriptor_classes(
    descriptor: &str,
    own: Option<&str>,
    out: &mut BTreeSet<String>,
) {
    let bytes = descriptor.as_bytes();
    let mut index = 0_usize;
    while index < bytes.len() {
        if bytes[index] == b'L' {
            let start = index + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != b';' && bytes[end] != b'<' {
                end += 1;
            }
            if end > start {
                let candidate = &descriptor[start..end];
                if !candidate.is_empty() && Some(candidate) != own {
                    out.insert(candidate.to_owned());
                }
            }
            index = end;
        }
        index += 1;
    }
}

fn extract_attribute_classes(
    pool: &ConstantPool,
    attributes: &[AttributeInfo],
    own: Option<&str>,
    out: &mut BTreeSet<String>,
) {
    for attribute in attributes {
        let Some(name) = pool.utf8_str(attribute.name_index) else {
            continue;
        };
        if name == "Signature" && attribute.info.len() == 2 {
            let sig_index = u16::from_be_bytes([attribute.info[0], attribute.info[1]]);
            if let Some(signature) = pool.utf8_str(sig_index) {
                extract_descriptor_classes(signature, own, out);
            }
        }
    }
}
