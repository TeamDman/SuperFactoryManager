use crate::AttributeInfo;
use crate::ByteCursor;
use crate::ClassFile;
use crate::ConstantPool;
use crate::InnerClassEntry;
use crate::RecordComponentInfo;
use crate::annotation_resolver::hash_annotations_attribute;
use crate::annotation_resolver::hash_constant_value;
use crate::annotation_resolver::hash_element_value_attribute;
use crate::annotation_resolver::hash_parameter_annotations_attribute;
use crate::annotation_resolver::hash_tagged_bytes;
use crate::annotation_resolver::hash_type_annotations_attribute;
use blake3::Hasher;
use eyre::Result;

const ACC_PRIVATE: u16 = 0x0002;

/// Compile-time Java ABI summary of a compiled `.class` file.
///
/// Captures all compile-time visible surface (class flags, hierarchy, non-private
/// fields/methods, compile-time `ConstantValue` constants, signatures, records,
/// sealed permitted subclasses, and annotations) while excluding method `Code` bodies
/// and constant-pool numbering so method-body edits keep the exact same `abi_hash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassAbi {
    pub internal_name: String,
    pub abi_hash: String,
    /// Blake3 hash of all non-private `ConstantValue` fields on this class, if any exist.
    pub constant_values_hash: Option<String>,
    pub referenced_classes: Vec<String>,
}

impl ClassAbi {
    /// Parses a `.class` buffer and computes its ABI summary.
    ///
    /// # Errors
    /// Returns an error if the classfile bytes are malformed.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let class_file = ClassFile::parse(bytes)?;
        Ok(Self::from_class_file(&class_file))
    }

    /// Computes the compile-time ABI hash and class reference set for a parsed [`ClassFile`].
    #[must_use]
    pub fn from_class_file(class: &ClassFile) -> Self {
        let pool = &class.constant_pool;
        let internal_name = class.this_class_name().unwrap_or_default().to_owned();
        let mut hasher = Hasher::new();
        hasher.update(b"sfm-class-abi-v1\n");
        hasher.update(&class.major_version.to_be_bytes());
        hasher.update(&class.minor_version.to_be_bytes());
        hasher.update(&class.access_flags.to_be_bytes());
        hash_tagged_bytes(&mut hasher, b"this", internal_name.as_bytes());
        hash_tagged_bytes(
            &mut hasher,
            b"super",
            class.super_class_name().unwrap_or_default().as_bytes(),
        );

        let mut interfaces = class.interface_names();
        interfaces.sort_unstable();
        hasher.update(&(interfaces.len() as u64).to_le_bytes());
        for interface in interfaces {
            hash_tagged_bytes(&mut hasher, b"iface", interface.as_bytes());
        }

        hash_abi_attributes(&mut hasher, pool, &class.attributes);

        let mut visible_fields: Vec<_> = class
            .fields
            .iter()
            .filter(|field| field.access_flags & ACC_PRIVATE == 0)
            .map(|field| {
                let name = pool.utf8_str(field.name_index).unwrap_or_default();
                let desc = pool.utf8_str(field.descriptor_index).unwrap_or_default();
                (name, desc, field)
            })
            .collect();
        visible_fields.sort_by(|left, right| (left.0, left.1).cmp(&(right.0, right.1)));
        let mut const_hasher = Hasher::new();
        const_hasher.update(b"sfm-class-consts-v1\n");
        let mut has_constant_values = false;
        hasher.update(&(visible_fields.len() as u64).to_le_bytes());
        for (name, desc, field) in visible_fields {
            hasher.update(b"field:");
            hasher.update(&field.access_flags.to_be_bytes());
            hash_tagged_bytes(&mut hasher, b"fn", name.as_bytes());
            hash_tagged_bytes(&mut hasher, b"fd", desc.as_bytes());
            hash_abi_attributes(&mut hasher, pool, &field.attributes);
            for attr in &field.attributes {
                if pool.utf8_str(attr.name_index) == Some("ConstantValue") {
                    has_constant_values = true;
                    hash_tagged_bytes(&mut const_hasher, b"cn", name.as_bytes());
                    hash_tagged_bytes(&mut const_hasher, b"cd", desc.as_bytes());
                    let _ = hash_u16_constant_value(&mut const_hasher, pool, &attr.info);
                }
            }
        }

        let mut visible_methods: Vec<_> = class
            .methods
            .iter()
            .filter(|method| method.access_flags & ACC_PRIVATE == 0)
            .map(|method| {
                let name = pool.utf8_str(method.name_index).unwrap_or_default();
                let desc = pool.utf8_str(method.descriptor_index).unwrap_or_default();
                (name, desc, method)
            })
            .collect();
        visible_methods.sort_by(|left, right| (left.0, left.1).cmp(&(right.0, right.1)));
        hasher.update(&(visible_methods.len() as u64).to_le_bytes());
        for (name, desc, method) in visible_methods {
            hasher.update(b"method:");
            hasher.update(&method.access_flags.to_be_bytes());
            hash_tagged_bytes(&mut hasher, b"mn", name.as_bytes());
            hash_tagged_bytes(&mut hasher, b"md", desc.as_bytes());
            hash_abi_attributes(&mut hasher, pool, &method.attributes);
        }

        let abi_hash = hasher.finalize().to_hex().to_string();
        let constant_values_hash =
            has_constant_values.then(|| const_hasher.finalize().to_hex().to_string());
        let referenced_classes = class.referenced_internal_classes().into_iter().collect();

        Self {
            internal_name,
            abi_hash,
            constant_values_hash,
            referenced_classes,
        }
    }
}

fn hash_abi_attributes(hasher: &mut Hasher, pool: &ConstantPool, attributes: &[AttributeInfo]) {
    let mut named: Vec<(&str, &AttributeInfo)> = attributes
        .iter()
        .filter_map(|attribute| Some((pool.utf8_str(attribute.name_index)?, attribute)))
        .filter(|(name, _)| is_abi_relevant_attribute(name))
        .collect();
    named.sort_by_key(|(name, _)| *name);

    hasher.update(&(named.len() as u64).to_le_bytes());
    for (name, attribute) in named {
        hash_tagged_bytes(hasher, b"attr", name.as_bytes());
        hash_single_abi_attribute(hasher, pool, name, &attribute.info);
    }
}

fn is_abi_relevant_attribute(name: &str) -> bool {
    matches!(
        name,
        "ConstantValue"
            | "Signature"
            | "Deprecated"
            | "Synthetic"
            | "Exceptions"
            | "InnerClasses"
            | "EnclosingMethod"
            | "NestHost"
            | "NestMembers"
            | "PermittedSubclasses"
            | "Record"
            | "MethodParameters"
            | "AnnotationDefault"
            | "RuntimeVisibleAnnotations"
            | "RuntimeInvisibleAnnotations"
            | "RuntimeVisibleParameterAnnotations"
            | "RuntimeInvisibleParameterAnnotations"
            | "RuntimeVisibleTypeAnnotations"
            | "RuntimeInvisibleTypeAnnotations"
    )
}

fn hash_single_abi_attribute(hasher: &mut Hasher, pool: &ConstantPool, name: &str, info: &[u8]) {
    let parsed = match name {
        "Deprecated" | "Synthetic" => Ok(()),
        "ConstantValue" => hash_u16_constant_value(hasher, pool, info),
        "Signature" => hash_u16_utf8(hasher, pool, info),
        "NestHost" => hash_u16_class(hasher, pool, info),
        "Exceptions" | "NestMembers" | "PermittedSubclasses" => {
            hash_sorted_class_list(hasher, pool, info)
        }
        "InnerClasses" => hash_inner_classes(hasher, pool, info),
        "EnclosingMethod" => hash_enclosing_method(hasher, pool, info),
        "MethodParameters" => hash_method_parameters(hasher, pool, info),
        "Record" => hash_record(hasher, pool, info),
        "AnnotationDefault" => hash_element_value_attribute(hasher, pool, info),
        "RuntimeVisibleAnnotations" | "RuntimeInvisibleAnnotations" => {
            hash_annotations_attribute(hasher, pool, info)
        }
        "RuntimeVisibleParameterAnnotations" | "RuntimeInvisibleParameterAnnotations" => {
            hash_parameter_annotations_attribute(hasher, pool, info)
        }
        "RuntimeVisibleTypeAnnotations" | "RuntimeInvisibleTypeAnnotations" => {
            hash_type_annotations_attribute(hasher, pool, info)
        }
        _ => {
            hash_tagged_bytes(hasher, b"opaque", info);
            Ok(())
        }
    };
    if parsed.is_err() {
        // Fallback to raw payload if an unusual attribute fails structured decoding.
        hash_tagged_bytes(hasher, b"fallback", info);
    }
}

fn hash_u16_constant_value(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let index = cursor.read_u16()?;
    hash_constant_value(hasher, pool, index);
    Ok(())
}

fn hash_u16_utf8(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let index = cursor.read_u16()?;
    hash_tagged_bytes(hasher, b"u8", pool.utf8_bytes(index).unwrap_or_default());
    Ok(())
}

fn hash_u16_class(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let index = cursor.read_u16()?;
    hash_tagged_bytes(
        hasher,
        b"cls",
        pool.class_name(index).unwrap_or_default().as_bytes(),
    );
    Ok(())
}

fn hash_sorted_class_list(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let count = usize::from(cursor.read_u16()?);
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let index = cursor.read_u16()?;
        names.push(pool.class_name(index).unwrap_or_default());
    }
    names.sort_unstable();
    hasher.update(&(names.len() as u64).to_le_bytes());
    for name in names {
        hash_tagged_bytes(hasher, b"cls", name.as_bytes());
    }
    Ok(())
}

fn hash_inner_classes(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let entries = InnerClassEntry::parse_attribute(info)?;
    let mut resolved: Vec<(&str, &str, &str, u16)> = entries
        .iter()
        .map(|entry| {
            let inner = pool
                .class_name(entry.inner_class_info_index)
                .unwrap_or_default();
            let outer = if entry.outer_class_info_index == 0 {
                ""
            } else {
                pool.class_name(entry.outer_class_info_index)
                    .unwrap_or_default()
            };
            let simple = if entry.inner_name_index == 0 {
                ""
            } else {
                pool.utf8_str(entry.inner_name_index).unwrap_or_default()
            };
            (inner, outer, simple, entry.inner_class_access_flags)
        })
        .collect();
    resolved.sort_unstable();
    hasher.update(&(resolved.len() as u64).to_le_bytes());
    for (inner, outer, simple, flags) in resolved {
        hash_tagged_bytes(hasher, b"in", inner.as_bytes());
        hash_tagged_bytes(hasher, b"out", outer.as_bytes());
        hash_tagged_bytes(hasher, b"sn", simple.as_bytes());
        hasher.update(&flags.to_be_bytes());
    }
    Ok(())
}

fn hash_enclosing_method(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let class_index = cursor.read_u16()?;
    let method_index = cursor.read_u16()?;
    hash_tagged_bytes(
        hasher,
        b"enc_c",
        pool.class_name(class_index).unwrap_or_default().as_bytes(),
    );
    if method_index != 0
        && let Some((name, desc)) = pool.name_and_type(method_index)
    {
        hash_tagged_bytes(hasher, b"enc_m", name.as_bytes());
        hash_tagged_bytes(hasher, b"enc_d", desc.as_bytes());
    }
    Ok(())
}

fn hash_method_parameters(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let mut cursor = ByteCursor::new(info);
    let count = usize::from(cursor.read_u8()?);
    hasher.update(&(count as u64).to_le_bytes());
    for _ in 0..count {
        let name_index = cursor.read_u16()?;
        let access_flags = cursor.read_u16()?;
        let name = if name_index == 0 {
            ""
        } else {
            pool.utf8_str(name_index).unwrap_or_default()
        };
        hash_tagged_bytes(hasher, b"mp", name.as_bytes());
        hasher.update(&access_flags.to_be_bytes());
    }
    Ok(())
}

fn hash_record(hasher: &mut Hasher, pool: &ConstantPool, info: &[u8]) -> Result<()> {
    let components = RecordComponentInfo::parse_attribute(info)?;
    hasher.update(&(components.len() as u64).to_le_bytes());
    for component in &components {
        hash_tagged_bytes(
            hasher,
            b"rcn",
            pool.utf8_bytes(component.name_index).unwrap_or_default(),
        );
        hash_tagged_bytes(
            hasher,
            b"rcd",
            pool.utf8_bytes(component.descriptor_index)
                .unwrap_or_default(),
        );
        hash_abi_attributes(hasher, pool, &component.attributes);
    }
    Ok(())
}
