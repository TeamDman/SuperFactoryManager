use crate::AttributeInfo;
use crate::BootstrapMethod;
use crate::ByteCursor;
use crate::ByteWriter;
use crate::ClassFile;
use crate::ClassHierarchy;
use crate::ConstantEntry;
use crate::ConstantPool;
use crate::InnerClassEntry;
use crate::JarArchive;
use crate::JarEntry;
use crate::MappingFile;
use crate::RecordComponentInfo;
use crate::RemapperOptions;
use crate::annotation_remapper::AnnotationSymbolMapper;
use crate::annotation_remapper::ConstantPoolInterner;
use crate::annotation_remapper::remap_annotation_default_attribute;
use crate::annotation_remapper::remap_annotations_attribute;
use crate::annotation_remapper::remap_parameter_annotations_attribute;
use crate::annotation_remapper::remap_type_annotations_attribute;
use crate::signature_remapper::remap_generic_signature;
use eyre::Context as _;
use eyre::Result;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::iter::once;
use std::path::Path;
use std::str::from_utf8;

const ACC_PUBLIC: u16 = 0x0001;
const ACC_PRIVATE: u16 = 0x0002;
const ACC_PROTECTED: u16 = 0x0004;
const ACC_STATIC: u16 = 0x0008;
const ACC_FINAL: u16 = 0x0010;

/// Inheritance-aware parallel JVM bytecode remapper replacing `SpecialSource` and `FART`
/// without rewriting method bytecode offsets or `StackMapTable` frames.
pub struct BytecodeRemapper<'a> {
    mapping: &'a MappingFile,
    hierarchy: &'a ClassHierarchy,
    options: RemapperOptions,
}

impl<'a> BytecodeRemapper<'a> {
    #[must_use]
    pub const fn new(
        mapping: &'a MappingFile,
        hierarchy: &'a ClassHierarchy,
        options: RemapperOptions,
    ) -> Self {
        Self {
            mapping,
            hierarchy,
            options,
        }
    }

    /// Remaps an internal class name or array descriptor (`[Lfoo/Bar;`).
    #[must_use]
    pub fn remap_class_or_array(&self, name: &str) -> String {
        if name.starts_with('[') {
            self.mapping.remap_descriptor(name)
        } else {
            self.mapping.remap_class(name)
        }
    }

    /// Resolves the mapped field name on `owner` for a field reference (`Fieldref`), walking
    /// superclasses and interfaces via `hierarchy` and stopping if a class declares its own
    /// unmapped shadowing field.
    #[must_use]
    pub fn remap_field_name(&self, owner: &str, name: &str) -> String {
        if owner.starts_with('[') {
            return name.to_owned();
        }
        if let Some(cls) = self.mapping.classes.get(owner)
            && let Some(field) = cls.fields.get(name)
        {
            return field.mapped.clone();
        }
        if self.hierarchy.declares_field(owner, name) {
            return name.to_owned();
        }
        for ancestor in self.hierarchy.ancestors(owner) {
            if let Some(cls) = self.mapping.classes.get(ancestor)
                && let Some(field) = cls.fields.get(name)
            {
                return field.mapped.clone();
            }
            if self.hierarchy.declares_field(ancestor, name) {
                return name.to_owned();
            }
        }
        name.to_owned()
    }

    /// Resolves the mapped field name for a field *declared* directly on `owner` (fields cannot
    /// be overridden in Java, so shadowing fields do not inherit parent renames).
    #[must_use]
    pub fn remap_declared_field_name(&self, owner: &str, name: &str) -> String {
        if let Some(cls) = self.mapping.classes.get(owner)
            && let Some(field) = cls.fields.get(name)
        {
            return field.mapped.clone();
        }
        name.to_owned()
    }

    /// Resolves the mapped method name on `owner`, walking superclasses and interfaces via `hierarchy`.
    ///
    /// Constructors (`<init>`), static initializers (`<clinit>`), and array methods are never remapped.
    #[must_use]
    pub fn remap_method_name(
        &self,
        owner: &str,
        name: &str,
        descriptor: &str,
        allow_inheritance: bool,
    ) -> String {
        if name == "<init>" || name == "<clinit>" || owner.starts_with('[') {
            return name.to_owned();
        }
        let key = (name.to_owned(), descriptor.to_owned());
        if let Some(cls) = self.mapping.classes.get(owner)
            && let Some(method) = cls.methods.get(&key)
        {
            return method.mapped.clone();
        }
        if allow_inheritance {
            for ancestor in self.hierarchy.ancestors(owner) {
                if self.hierarchy.is_interface(ancestor)
                    && self
                        .hierarchy
                        .declared_method_access(ancestor, name, descriptor)
                        .is_some_and(|flags| (flags & (ACC_PRIVATE | ACC_STATIC)) != 0)
                {
                    continue;
                }
                if let Some(cls) = self.mapping.classes.get(ancestor)
                    && let Some(method) = cls.methods.get(&key)
                {
                    return method.mapped.clone();
                }
            }
        }
        name.to_owned()
    }

    /// Resolves an annotation element name (0-arg method on the annotation type).
    #[must_use]
    pub fn remap_annotation_element_name(
        &self,
        annotation_desc: &str,
        element_name: &str,
    ) -> String {
        let Some(owner) = annotation_desc
            .strip_prefix('L')
            .and_then(|rest| rest.strip_suffix(';'))
        else {
            return element_name.to_owned();
        };
        for candidate in once(owner).chain(self.hierarchy.ancestors(owner)) {
            if let Some(cls) = self.mapping.classes.get(candidate) {
                for method in cls.methods.values() {
                    if method.original == element_name && method.descriptor.starts_with("()") {
                        return method.mapped.clone();
                    }
                }
            }
        }
        element_name.to_owned()
    }

    /// Remaps all `.class` entries in `archive` in parallel across all CPU cores.
    ///
    /// # Errors
    /// Returns an error if any `.class` file fails parsing, remapping, or serialization.
    pub fn remap_archive(&self, archive: &JarArchive) -> Result<JarArchive> {
        let results: Vec<Result<Option<JarEntry>>> = archive
            .entries
            .par_iter()
            .map(|entry| {
                if self.options.strip_signatures
                    && crate::jar_archive::is_jar_signature_entry(&entry.name)
                {
                    return Ok(None);
                }
                if !has_class_extension(&entry.name) {
                    return Ok(Some(entry.clone()));
                }
                let (mapped_name, remapped_bytes) = self
                    .remap_class_bytes(&entry.bytes)
                    .wrap_err_with(|| format!("Failed to remap class {}", entry.name))?;
                let target_name = if mapped_name.is_empty() {
                    entry.name.clone()
                } else {
                    format!("{mapped_name}.class")
                };
                Ok(Some(JarEntry {
                    name: target_name,
                    bytes: remapped_bytes,
                }))
            })
            .collect();

        let mut merged: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for item in results {
            if let Some(entry) = item? {
                merged.insert(entry.name, entry.bytes);
            }
        }
        let mut output = JarArchive {
            entries: merged
                .into_iter()
                .map(|(name, bytes)| JarEntry { name, bytes })
                .collect(),
        };
        if self.options.strip_signatures {
            output.strip_signatures();
        }
        Ok(output)
    }

    /// Parses, remaps, and re-serializes a single `.class` payload, returning
    /// `(mapped_internal_name, remapped_bytes)`.
    ///
    /// # Errors
    /// Returns an error if the classfile cannot be parsed, remapped, or serialized.
    pub fn remap_class_bytes(&self, bytes: &[u8]) -> Result<(String, Vec<u8>)> {
        if bytes.len() < 4 || bytes.get(..4) != Some(&[0xCA, 0xFE, 0xBA, 0xBE]) {
            return Ok((String::new(), bytes.to_vec()));
        }
        let mut class = ClassFile::parse(bytes)?;
        let changed = self.remap_class_file(&mut class)?;
        let mapped_name = class.this_class_name().unwrap_or("").to_owned();
        if changed {
            Ok((mapped_name, class.to_bytes()?))
        } else {
            Ok((mapped_name, bytes.to_vec()))
        }
    }

    /// Remaps `class` in place and returns `true` if any symbol or attribute changed.
    ///
    /// Preserves all existing constant-pool entry indices for `Class`, `String`, `Fieldref`,
    /// `Methodref`, `InterfaceMethodref`, `MethodHandle`, `MethodType`, `Dynamic`, and
    /// `InvokeDynamic` so `Code` byte offsets, `ldc` indices, and `StackMapTable` stay exact.
    ///
    /// # Errors
    /// Returns an error if an attribute is malformed or the constant pool overflows `u16::MAX`.
    #[expect(
        clippy::too_many_lines,
        reason = "Keeps the ordered classfile remap stages (snapshot, CP, members, attributes) clear and atomic."
    )]
    pub fn remap_class_file(&self, class: &mut ClassFile) -> Result<bool> {
        let orig_this = class.this_class_name().unwrap_or("").to_owned();
        let orig_super = class.super_class_name().unwrap_or("").to_owned();
        let orig_pool = class.constant_pool.clone();
        let mut bootstrap_methods = parse_bootstrap_methods(class)?;

        let mut interner = ConstantPoolInterner::from_pool(&class.constant_pool);
        let mut changed = false;

        // 1. Remap CONSTANT_Class, CONSTANT_MethodType, CONSTANT_Fieldref, CONSTANT_Methodref,
        //    CONSTANT_InterfaceMethodref, CONSTANT_InvokeDynamic, CONSTANT_Dynamic, CONSTANT_String
        //    in place at their original CP indices.
        let orig_len = orig_pool.entries().len();
        for idx in 1..orig_len {
            match &orig_pool.entries()[idx] {
                ConstantEntry::Class { name_index } => {
                    if let Some(orig_name) = orig_pool.utf8_str(*name_index) {
                        let mapped = self.remap_class_or_array(orig_name);
                        if mapped != orig_name {
                            let new_utf8 =
                                interner.intern_utf8(&mut class.constant_pool, &mapped)?;
                            class.constant_pool.entries_mut()[idx] = ConstantEntry::Class {
                                name_index: new_utf8,
                            };
                            changed = true;
                        }
                    }
                }
                ConstantEntry::MethodType { descriptor_index } => {
                    if let Some(orig_desc) = orig_pool.utf8_str(*descriptor_index) {
                        let mapped = self.mapping.remap_descriptor(orig_desc);
                        if mapped != orig_desc {
                            let new_utf8 =
                                interner.intern_utf8(&mut class.constant_pool, &mapped)?;
                            class.constant_pool.entries_mut()[idx] = ConstantEntry::MethodType {
                                descriptor_index: new_utf8,
                            };
                            changed = true;
                        }
                    }
                }
                ConstantEntry::Fieldref {
                    class_index,
                    name_and_type_index,
                } => {
                    if let (Some(owner), Some((name, desc))) = (
                        orig_pool.class_name(*class_index),
                        orig_pool.name_and_type(*name_and_type_index),
                    ) {
                        let mapped_name = self.remap_field_name(owner, name);
                        let mapped_desc = self.mapping.remap_descriptor(desc);
                        if mapped_name != name || mapped_desc != desc {
                            let n_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_name)?;
                            let d_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                            let nat_idx = interner.intern_name_and_type(
                                &mut class.constant_pool,
                                n_idx,
                                d_idx,
                            )?;
                            class.constant_pool.entries_mut()[idx] = ConstantEntry::Fieldref {
                                class_index: *class_index,
                                name_and_type_index: nat_idx,
                            };
                            changed = true;
                        }
                    }
                }
                ConstantEntry::Methodref {
                    class_index,
                    name_and_type_index,
                } => {
                    if let (Some(owner), Some((name, desc))) = (
                        orig_pool.class_name(*class_index),
                        orig_pool.name_and_type(*name_and_type_index),
                    ) {
                        let mapped_name = self.remap_method_name(owner, name, desc, true);
                        let mapped_desc = self.mapping.remap_descriptor(desc);
                        if mapped_name != name || mapped_desc != desc {
                            let n_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_name)?;
                            let d_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                            let nat_idx = interner.intern_name_and_type(
                                &mut class.constant_pool,
                                n_idx,
                                d_idx,
                            )?;
                            class.constant_pool.entries_mut()[idx] = ConstantEntry::Methodref {
                                class_index: *class_index,
                                name_and_type_index: nat_idx,
                            };
                            changed = true;
                        }
                    }
                }
                ConstantEntry::InterfaceMethodref {
                    class_index,
                    name_and_type_index,
                } => {
                    if let (Some(owner), Some((name, desc))) = (
                        orig_pool.class_name(*class_index),
                        orig_pool.name_and_type(*name_and_type_index),
                    ) {
                        let mapped_name = self.remap_method_name(owner, name, desc, true);
                        let mapped_desc = self.mapping.remap_descriptor(desc);
                        if mapped_name != name || mapped_desc != desc {
                            let n_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_name)?;
                            let d_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                            let nat_idx = interner.intern_name_and_type(
                                &mut class.constant_pool,
                                n_idx,
                                d_idx,
                            )?;
                            class.constant_pool.entries_mut()[idx] =
                                ConstantEntry::InterfaceMethodref {
                                    class_index: *class_index,
                                    name_and_type_index: nat_idx,
                                };
                            changed = true;
                        }
                    }
                }
                ConstantEntry::InvokeDynamic {
                    bootstrap_method_attr_index,
                    name_and_type_index,
                } => {
                    if let Some((name, desc)) = orig_pool.name_and_type(*name_and_type_index) {
                        let mapped_name = self.remap_invokedynamic_name(
                            &orig_pool,
                            &bootstrap_methods,
                            *bootstrap_method_attr_index,
                            name,
                            desc,
                        );
                        let mapped_desc = self.mapping.remap_descriptor(desc);
                        if mapped_name != name || mapped_desc != desc {
                            let n_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_name)?;
                            let d_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                            let nat_idx = interner.intern_name_and_type(
                                &mut class.constant_pool,
                                n_idx,
                                d_idx,
                            )?;
                            class.constant_pool.entries_mut()[idx] = ConstantEntry::InvokeDynamic {
                                bootstrap_method_attr_index: *bootstrap_method_attr_index,
                                name_and_type_index: nat_idx,
                            };
                            changed = true;
                        }
                    }
                }
                ConstantEntry::Dynamic {
                    bootstrap_method_attr_index,
                    name_and_type_index,
                } => {
                    if let Some((name, desc)) = orig_pool.name_and_type(*name_and_type_index) {
                        let mapped_desc = self.mapping.remap_descriptor(desc);
                        if mapped_desc != desc {
                            let n_idx = interner.intern_utf8(&mut class.constant_pool, name)?;
                            let d_idx =
                                interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                            let nat_idx = interner.intern_name_and_type(
                                &mut class.constant_pool,
                                n_idx,
                                d_idx,
                            )?;
                            class.constant_pool.entries_mut()[idx] = ConstantEntry::Dynamic {
                                bootstrap_method_attr_index: *bootstrap_method_attr_index,
                                name_and_type_index: nat_idx,
                            };
                            changed = true;
                        }
                    }
                }
                _ => {}
            }
        }

        // 1b. Remap ObjectMethods.bootstrap semicolon-separated record component names string
        //     by allocating a fresh CONSTANT_String and updating BootstrapMethods (avoiding
        //     aliasing any ldc string literal sharing the original CONSTANT_String slot).
        let bsm_changed = self.remap_record_object_methods_bsm(
            &orig_pool,
            &mut bootstrap_methods,
            &mut class.constant_pool,
            &mut interner,
        )?;
        if bsm_changed {
            for attr in &mut class.attributes {
                if orig_pool.utf8_str(attr.name_index) == Some("BootstrapMethods") {
                    attr.info = BootstrapMethod::write_attribute(&bootstrap_methods)?;
                }
            }
            changed = true;
        }

        // 2. Remap fields (declarations + attributes + optional RecordFixer field visibility).
        let is_record = orig_super == "java/lang/Record";
        for field in &mut class.fields {
            if let Some(orig_name) = orig_pool.utf8_str(field.name_index) {
                let mapped_name = self.remap_declared_field_name(&orig_this, orig_name);
                if mapped_name != orig_name {
                    field.name_index =
                        interner.intern_utf8(&mut class.constant_pool, &mapped_name)?;
                    changed = true;
                }
            }
            if let Some(orig_desc) = orig_pool.utf8_str(field.descriptor_index) {
                let mapped_desc = self.mapping.remap_descriptor(orig_desc);
                if mapped_desc != orig_desc {
                    field.descriptor_index =
                        interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                    changed = true;
                }
            }
            if self.options.fix_records
                && is_record
                && (field.access_flags & (ACC_FINAL | ACC_STATIC)) == ACC_FINAL
            {
                let fixed = (field.access_flags & !(ACC_PUBLIC | ACC_PROTECTED)) | ACC_PRIVATE;
                if fixed != field.access_flags {
                    field.access_flags = fixed;
                    changed = true;
                }
            }
            changed |= self.remap_member_attributes(
                &orig_pool,
                &mut field.attributes,
                None,
                &mut class.constant_pool,
                &mut interner,
            )?;
        }

        // 3. Remap methods (declarations + attributes + Code sub-attributes).
        for method in &mut class.methods {
            let orig_name = orig_pool.utf8_str(method.name_index).unwrap_or("");
            let orig_desc = orig_pool.utf8_str(method.descriptor_index).unwrap_or("");
            let param_names =
                self.method_parameter_names(&orig_this, orig_name, orig_desc, method.access_flags);
            let mapped_name = self.remap_method_name(&orig_this, orig_name, orig_desc, true);
            if mapped_name != orig_name {
                method.name_index = interner.intern_utf8(&mut class.constant_pool, &mapped_name)?;
                changed = true;
            }
            let mapped_desc = self.mapping.remap_descriptor(orig_desc);
            if mapped_desc != orig_desc {
                method.descriptor_index =
                    interner.intern_utf8(&mut class.constant_pool, &mapped_desc)?;
                changed = true;
            }
            changed |= self.remap_member_attributes(
                &orig_pool,
                &mut method.attributes,
                param_names.as_ref(),
                &mut class.constant_pool,
                &mut interner,
            )?;
        }

        // 4. Remap class-level attributes.
        let mut has_record_attr = false;
        let mut has_source_file_attr = false;
        let mapped_this = self.mapping.remap_class(&orig_this);
        for attr in &mut class.attributes {
            let attr_name = orig_pool.utf8_str(attr.name_index).unwrap_or("");
            match attr_name {
                "Signature" => {
                    changed |= self.remap_signature_attribute(
                        &orig_pool,
                        attr,
                        &mut class.constant_pool,
                        &mut interner,
                    )?;
                }
                "InnerClasses" => {
                    changed |= self.remap_inner_classes_attribute(
                        &orig_pool,
                        attr,
                        &mut class.constant_pool,
                        &mut interner,
                    )?;
                }
                "EnclosingMethod" => {
                    changed |= self.remap_enclosing_method_attribute(
                        &orig_pool,
                        attr,
                        &mut class.constant_pool,
                        &mut interner,
                    )?;
                }
                "Record" => {
                    has_record_attr = true;
                    changed |= self.remap_record_attribute(
                        &orig_this,
                        &orig_pool,
                        attr,
                        &mut class.constant_pool,
                        &mut interner,
                    )?;
                }
                "SourceFile" => {
                    has_source_file_attr = true;
                    if self.options.fix_source_file {
                        let expected = source_file_for_internal_name(&mapped_this);
                        if attr.info.len() == 2 {
                            let cur_idx = u16::from_be_bytes([attr.info[0], attr.info[1]]);
                            let cur = orig_pool.utf8_str(cur_idx).unwrap_or("");
                            if cur != expected {
                                let new_idx =
                                    interner.intern_utf8(&mut class.constant_pool, &expected)?;
                                attr.info = new_idx.to_be_bytes().to_vec();
                                changed = true;
                            }
                        }
                    }
                }
                "RuntimeVisibleAnnotations" | "RuntimeInvisibleAnnotations" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner: &mut interner,
                    };
                    if let Some(updated) = remap_annotations_attribute(
                        &attr.info,
                        &mut class.constant_pool,
                        &mut adapter,
                    )? {
                        attr.info = updated;
                        changed = true;
                    }
                }
                "RuntimeVisibleTypeAnnotations" | "RuntimeInvisibleTypeAnnotations" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner: &mut interner,
                    };
                    if let Some(updated) = remap_type_annotations_attribute(
                        &attr.info,
                        &mut class.constant_pool,
                        &mut adapter,
                    )? {
                        attr.info = updated;
                        changed = true;
                    }
                }
                _ => {}
            }
        }

        if self.options.fix_source_file && !has_source_file_attr && !mapped_this.is_empty() {
            let attr_name_idx = interner.intern_utf8(&mut class.constant_pool, "SourceFile")?;
            let src_idx = interner.intern_utf8(
                &mut class.constant_pool,
                &source_file_for_internal_name(&mapped_this),
            )?;
            class.attributes.push(AttributeInfo {
                name_index: attr_name_idx,
                info: src_idx.to_be_bytes().to_vec(),
            });
            changed = true;
        }

        if self.options.fix_records && is_record && !has_record_attr {
            let mut components = Vec::new();
            for field in &class.fields {
                if (field.access_flags & (ACC_FINAL | ACC_STATIC)) == ACC_FINAL {
                    let mut comp_attrs = Vec::new();
                    for f_attr in &field.attributes {
                        if class.constant_pool.utf8_str(f_attr.name_index) == Some("Signature") {
                            comp_attrs.push(f_attr.clone());
                        }
                    }
                    components.push(RecordComponentInfo {
                        name_index: field.name_index,
                        descriptor_index: field.descriptor_index,
                        attributes: comp_attrs,
                    });
                }
            }
            if !components.is_empty() {
                let record_name_idx = interner.intern_utf8(&mut class.constant_pool, "Record")?;
                let info = RecordComponentInfo::write_attribute(&components)?;
                class.attributes.push(AttributeInfo {
                    name_index: record_name_idx,
                    info,
                });
                changed = true;
            }
        }

        // 5. Optional unique SRG member-name sweep across all CONSTANT_Utf8 entries (matches
        //    srg_constant_rewrite for Mixin @Shadow/@Accessor/@Invoker and reflection constants).
        if let Some(srg_map) = &self.options.srg_member_constants {
            for entry in class.constant_pool.entries_mut().iter_mut().skip(1) {
                if let ConstantEntry::Utf8(bytes) = entry
                    && let Ok(text) = from_utf8(bytes)
                    && let Some(replacement) = srg_map.get(text)
                    && replacement != text
                {
                    *bytes = replacement.as_bytes().to_vec();
                    changed = true;
                }
            }
        }

        Ok(changed)
    }

    fn remap_invokedynamic_name(
        &self,
        orig_pool: &ConstantPool,
        bootstrap_methods: &[BootstrapMethod],
        bsm_index: u16,
        name: &str,
        indy_desc: &str,
    ) -> String {
        let Some(bsm) = bootstrap_methods.get(usize::from(bsm_index)) else {
            return name.to_owned();
        };
        let Some(ConstantEntry::MethodHandle {
            reference_kind: 6, // REF_invokeStatic
            reference_index,
        }) = orig_pool.get(bsm.bootstrap_method_ref)
        else {
            return name.to_owned();
        };
        let Some((bsm_owner, bsm_name, _bsm_desc)) = orig_pool.member_ref(*reference_index) else {
            return name.to_owned();
        };
        if bsm_owner != "java/lang/invoke/LambdaMetafactory"
            || (bsm_name != "metafactory" && bsm_name != "altMetafactory")
        {
            return name.to_owned();
        }
        let Some(&sam_mt_index) = bsm.bootstrap_arguments.first() else {
            return name.to_owned();
        };
        let Some(ConstantEntry::MethodType { descriptor_index }) = orig_pool.get(sam_mt_index)
        else {
            return name.to_owned();
        };
        let Some(sam_desc) = orig_pool.utf8_str(*descriptor_index) else {
            return name.to_owned();
        };
        let Some(return_type) = indy_desc.rsplit_once(')').map(|(_, ret)| ret) else {
            return name.to_owned();
        };
        let Some(sam_owner) = return_type
            .strip_prefix('L')
            .and_then(|rest| rest.strip_suffix(';'))
        else {
            return name.to_owned();
        };
        self.remap_method_name(sam_owner, name, sam_desc, true)
    }

    fn remap_record_object_methods_bsm(
        &self,
        orig_pool: &ConstantPool,
        bootstrap_methods: &mut [BootstrapMethod],
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        let mut changed = false;
        for bsm in bootstrap_methods {
            let Some(ConstantEntry::MethodHandle {
                reference_kind: 6,
                reference_index,
            }) = orig_pool.get(bsm.bootstrap_method_ref)
            else {
                continue;
            };
            let Some((bsm_owner, bsm_name, _)) = orig_pool.member_ref(*reference_index) else {
                continue;
            };
            if bsm_owner != "java/lang/runtime/ObjectMethods" || bsm_name != "bootstrap" {
                continue;
            }
            if bsm.bootstrap_arguments.len() < 2 {
                continue;
            }
            let record_class_idx = bsm.bootstrap_arguments[0];
            let names_str_idx = bsm.bootstrap_arguments[1];
            let Some(record_owner) = orig_pool.class_name(record_class_idx) else {
                continue;
            };
            let Some(ConstantEntry::String { string_index }) = orig_pool.get(names_str_idx) else {
                continue;
            };
            let Some(orig_names) = orig_pool.utf8_str(*string_index) else {
                continue;
            };
            if orig_names.is_empty() {
                continue;
            }
            let mapped_names: Vec<String> = orig_names
                .split(';')
                .map(|part| self.remap_declared_field_name(record_owner, part))
                .collect();
            let joined = mapped_names.join(";");
            if joined != orig_names {
                let new_str_idx = interner.append_string(pool, &joined)?;
                bsm.bootstrap_arguments[1] = new_str_idx;
                changed = true;
            }
        }
        Ok(changed)
    }

    fn remap_member_attributes(
        &self,
        orig_pool: &ConstantPool,
        attributes: &mut [AttributeInfo],
        param_names: Option<&MethodParameterNames<'_>>,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        let mut changed = false;
        for attr in attributes {
            let attr_name = orig_pool.utf8_str(attr.name_index).unwrap_or("");
            match attr_name {
                "Signature" => {
                    changed |= self.remap_signature_attribute(orig_pool, attr, pool, interner)?;
                }
                "Code" => {
                    changed |= self.remap_code_sub_attributes(
                        orig_pool,
                        attr,
                        param_names,
                        pool,
                        interner,
                    )?;
                }
                "MethodParameters" => {
                    if let Some(params) = param_names {
                        changed |= remap_method_parameters_attribute(
                            orig_pool, attr, params, pool, interner,
                        )?;
                    }
                }
                "RuntimeVisibleAnnotations" | "RuntimeInvisibleAnnotations" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner,
                    };
                    if let Some(updated) =
                        remap_annotations_attribute(&attr.info, pool, &mut adapter)?
                    {
                        attr.info = updated;
                        changed = true;
                    }
                }
                "RuntimeVisibleParameterAnnotations" | "RuntimeInvisibleParameterAnnotations" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner,
                    };
                    if let Some(updated) =
                        remap_parameter_annotations_attribute(&attr.info, pool, &mut adapter)?
                    {
                        attr.info = updated;
                        changed = true;
                    }
                }
                "RuntimeVisibleTypeAnnotations" | "RuntimeInvisibleTypeAnnotations" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner,
                    };
                    if let Some(updated) =
                        remap_type_annotations_attribute(&attr.info, pool, &mut adapter)?
                    {
                        attr.info = updated;
                        changed = true;
                    }
                }
                "AnnotationDefault" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner,
                    };
                    if let Some(updated) =
                        remap_annotation_default_attribute(&attr.info, pool, &mut adapter)?
                    {
                        attr.info = updated;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        Ok(changed)
    }

    fn remap_signature_attribute(
        &self,
        orig_pool: &ConstantPool,
        attr: &mut AttributeInfo,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        if attr.info.len() != 2 {
            return Ok(false);
        }
        let sig_idx = u16::from_be_bytes([attr.info[0], attr.info[1]]);
        let Some(orig_sig) = orig_pool.utf8_str(sig_idx) else {
            return Ok(false);
        };
        let mapped = remap_generic_signature(orig_sig, self.mapping);
        if mapped == orig_sig {
            Ok(false)
        } else {
            let new_idx = interner.intern_utf8(pool, &mapped)?;
            attr.info = new_idx.to_be_bytes().to_vec();
            Ok(true)
        }
    }

    fn remap_inner_classes_attribute(
        &self,
        orig_pool: &ConstantPool,
        attr: &mut AttributeInfo,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        let mut entries = InnerClassEntry::parse_attribute(&attr.info)?;
        let mut changed = false;
        for entry in &mut entries {
            if entry.inner_name_index == 0 {
                continue;
            }
            let Some(orig_inner_cls) = orig_pool.class_name(entry.inner_class_info_index) else {
                continue;
            };
            let mapped_inner_cls = self.mapping.remap_class(orig_inner_cls);
            if mapped_inner_cls == orig_inner_cls {
                continue;
            }
            let mapped_outer_cls = if entry.outer_class_info_index != 0 {
                orig_pool
                    .class_name(entry.outer_class_info_index)
                    .map(|outer| self.mapping.remap_class(outer))
            } else {
                None
            };
            let derived_simple = mapped_outer_cls
                .as_deref()
                .and_then(|outer| {
                    mapped_inner_cls
                        .strip_prefix(outer)
                        .and_then(|rest| rest.strip_prefix('$'))
                })
                .or_else(|| mapped_inner_cls.rsplit_once('$').map(|(_, tail)| tail));
            if let Some(new_simple) = derived_simple {
                let stripped = new_simple.trim_start_matches(|ch: char| ch.is_ascii_digit());
                let candidate = if stripped.is_empty() {
                    new_simple
                } else {
                    stripped
                };
                let orig_simple = orig_pool.utf8_str(entry.inner_name_index).unwrap_or("");
                if candidate != orig_simple {
                    entry.inner_name_index = interner.intern_utf8(pool, candidate)?;
                    changed = true;
                }
            }
        }
        if changed {
            attr.info = InnerClassEntry::write_attribute(&entries)?;
        }
        Ok(changed)
    }

    fn remap_enclosing_method_attribute(
        &self,
        orig_pool: &ConstantPool,
        attr: &mut AttributeInfo,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        if attr.info.len() != 4 {
            return Ok(false);
        }
        let class_index = u16::from_be_bytes([attr.info[0], attr.info[1]]);
        let method_index = u16::from_be_bytes([attr.info[2], attr.info[3]]);
        if method_index == 0 {
            return Ok(false);
        }
        let Some(owner) = orig_pool.class_name(class_index) else {
            return Ok(false);
        };
        let Some((name, desc)) = orig_pool.name_and_type(method_index) else {
            return Ok(false);
        };
        let mapped_name = self.remap_method_name(owner, name, desc, true);
        let mapped_desc = self.mapping.remap_descriptor(desc);
        if mapped_name == name && mapped_desc == desc {
            return Ok(false);
        }
        let n_idx = interner.intern_utf8(pool, &mapped_name)?;
        let d_idx = interner.intern_utf8(pool, &mapped_desc)?;
        let nat_idx = interner.intern_name_and_type(pool, n_idx, d_idx)?;
        let mut out = [0_u8; 4];
        out[0..2].copy_from_slice(&class_index.to_be_bytes());
        out[2..4].copy_from_slice(&nat_idx.to_be_bytes());
        attr.info = out.to_vec();
        Ok(true)
    }

    fn remap_record_attribute(
        &self,
        orig_this: &str,
        orig_pool: &ConstantPool,
        attr: &mut AttributeInfo,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        let mut components = RecordComponentInfo::parse_attribute(&attr.info)?;
        let mut changed = false;
        for comp in &mut components {
            if let Some(orig_name) = orig_pool.utf8_str(comp.name_index) {
                let mapped_name = self.remap_declared_field_name(orig_this, orig_name);
                if mapped_name != orig_name {
                    comp.name_index = interner.intern_utf8(pool, &mapped_name)?;
                    changed = true;
                }
            }
            if let Some(orig_desc) = orig_pool.utf8_str(comp.descriptor_index) {
                let mapped_desc = self.mapping.remap_descriptor(orig_desc);
                if mapped_desc != orig_desc {
                    comp.descriptor_index = interner.intern_utf8(pool, &mapped_desc)?;
                    changed = true;
                }
            }
            changed |= self.remap_member_attributes(
                orig_pool,
                &mut comp.attributes,
                None,
                pool,
                interner,
            )?;
        }
        if changed {
            attr.info = RecordComponentInfo::write_attribute(&components)?;
        }
        Ok(changed)
    }

    fn method_parameter_names(
        &self,
        owner: &str,
        orig_name: &str,
        orig_desc: &str,
        access_flags: u16,
    ) -> Option<MethodParameterNames<'a>> {
        if orig_desc.starts_with("()") {
            return None;
        }
        let key = (orig_name.to_owned(), orig_desc.to_owned());
        let allow_inheritance = orig_name != "<init>" && orig_name != "<clinit>";
        let mapping_method = self
            .mapping
            .classes
            .get(owner)
            .and_then(|cls| cls.methods.get(&key))
            .filter(|m| !m.parameters.is_empty())
            .or_else(|| {
                if !allow_inheritance {
                    return None;
                }
                self.hierarchy.ancestors(owner).iter().find_map(|ancestor| {
                    self.mapping
                        .classes
                        .get(*ancestor)
                        .and_then(|cls| cls.methods.get(&key))
                        .filter(|m| !m.parameters.is_empty())
                })
            })?;

        let arg_sizes = method_argument_slot_sizes(orig_desc);
        let mut by_ordinal = Vec::with_capacity(arg_sizes.len());
        let mut by_slot = Vec::with_capacity(arg_sizes.len() + 2);
        if (access_flags & ACC_STATIC) == 0 {
            by_slot.push(Some("this"));
        }
        for (ordinal, slot_size) in arg_sizes.into_iter().enumerate() {
            let mapped = mapping_method
                .parameters
                .get(&ordinal)
                .map(|(_, mapped_name)| mapped_name.as_str());
            by_ordinal.push(mapped);
            by_slot.push(mapped);
            if slot_size == 2 {
                by_slot.push(mapped);
            }
        }
        Some(MethodParameterNames {
            by_ordinal,
            by_slot,
        })
    }

    fn remap_code_sub_attributes(
        &self,
        orig_pool: &ConstantPool,
        attr: &mut AttributeInfo,
        param_names: Option<&MethodParameterNames<'_>>,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        let mut cursor = ByteCursor::new(&attr.info);
        let max_stack = cursor.read_u16()?;
        let max_locals = cursor.read_u16()?;
        let code_len = usize::try_from(cursor.read_u32()?)
            .wrap_err("Code attribute code_length overflows usize")?;
        let code_bytes = cursor.read_bytes(code_len)?;
        let exc_count = usize::from(cursor.read_u16()?);
        let exc_bytes = cursor.read_bytes(exc_count * 8)?;
        let mut sub_attrs = AttributeInfo::parse_list(&mut cursor)?;

        let mut changed = false;
        for sub in &mut sub_attrs {
            let name = orig_pool.utf8_str(sub.name_index).unwrap_or("");
            match name {
                "LocalVariableTable" => {
                    changed |= self.remap_local_var_table(
                        orig_pool,
                        sub,
                        false,
                        param_names,
                        pool,
                        interner,
                    )?;
                }
                "LocalVariableTypeTable" => {
                    changed |= self.remap_local_var_table(
                        orig_pool,
                        sub,
                        true,
                        param_names,
                        pool,
                        interner,
                    )?;
                }
                "RuntimeVisibleTypeAnnotations" | "RuntimeInvisibleTypeAnnotations" => {
                    let mut adapter = MapperAdapter {
                        remapper: self,
                        interner,
                    };
                    if let Some(updated) =
                        remap_type_annotations_attribute(&sub.info, pool, &mut adapter)?
                    {
                        sub.info = updated;
                        changed = true;
                    }
                }
                _ => {}
            }
        }

        if !changed {
            return Ok(false);
        }

        let mut writer = ByteWriter::with_capacity(attr.info.len());
        writer.write_u16(max_stack);
        writer.write_u16(max_locals);
        writer.write_u32(u32::try_from(code_bytes.len())?);
        writer.write_bytes(code_bytes);
        writer.write_u16(u16::try_from(exc_count)?);
        writer.write_bytes(exc_bytes);
        AttributeInfo::write_list(&sub_attrs, &mut writer)?;
        attr.info = writer.into_bytes();
        Ok(true)
    }

    fn remap_local_var_table(
        &self,
        orig_pool: &ConstantPool,
        attr: &mut AttributeInfo,
        is_generic_signature: bool,
        param_names: Option<&MethodParameterNames<'_>>,
        pool: &mut ConstantPool,
        interner: &mut ConstantPoolInterner,
    ) -> Result<bool> {
        let mut cursor = ByteCursor::new(&attr.info);
        let mut writer = ByteWriter::with_capacity(attr.info.len());
        let count = cursor.read_u16()?;
        writer.write_u16(count);
        let mut changed = false;
        for _ in 0..count {
            let start_pc = cursor.read_u16()?;
            let length = cursor.read_u16()?;
            let name_index = cursor.read_u16()?;
            let desc_index = cursor.read_u16()?;
            let slot_index = cursor.read_u16()?;

            let out_name = if let Some(mapped_param) = param_names
                .and_then(|params| params.by_slot.get(usize::from(slot_index)))
                .copied()
                .flatten()
                && orig_pool.utf8_str(name_index) != Some(mapped_param)
            {
                changed = true;
                interner.intern_utf8(pool, mapped_param)?
            } else {
                name_index
            };

            let out_desc = if let Some(orig) = orig_pool.utf8_str(desc_index) {
                let mapped = if is_generic_signature {
                    remap_generic_signature(orig, self.mapping)
                } else {
                    self.mapping.remap_descriptor(orig)
                };
                if mapped == orig {
                    desc_index
                } else {
                    changed = true;
                    interner.intern_utf8(pool, &mapped)?
                }
            } else {
                desc_index
            };

            writer.write_u16(start_pc);
            writer.write_u16(length);
            writer.write_u16(out_name);
            writer.write_u16(out_desc);
            writer.write_u16(slot_index);
        }
        if changed {
            attr.info = writer.into_bytes();
        }
        Ok(changed)
    }
}

struct MethodParameterNames<'a> {
    by_ordinal: Vec<Option<&'a str>>,
    by_slot: Vec<Option<&'a str>>,
}

fn method_argument_slot_sizes(descriptor: &str) -> Vec<u8> {
    let bytes = descriptor.as_bytes();
    let mut sizes = Vec::new();
    let mut index = 0;
    if bytes.first() != Some(&b'(') {
        return sizes;
    }
    index += 1;
    while index < bytes.len() && bytes[index] != b')' {
        match bytes[index] {
            b'J' | b'D' => {
                sizes.push(2);
                index += 1;
            }
            b'L' => {
                sizes.push(1);
                while index < bytes.len() && bytes[index] != b';' {
                    index += 1;
                }
                if index < bytes.len() {
                    index += 1;
                }
            }
            b'[' => {
                sizes.push(1);
                while index < bytes.len() && bytes[index] == b'[' {
                    index += 1;
                }
                if index < bytes.len() && bytes[index] == b'L' {
                    while index < bytes.len() && bytes[index] != b';' {
                        index += 1;
                    }
                }
                if index < bytes.len() {
                    index += 1;
                }
            }
            _ => {
                sizes.push(1);
                index += 1;
            }
        }
    }
    sizes
}

fn remap_method_parameters_attribute(
    orig_pool: &ConstantPool,
    attr: &mut AttributeInfo,
    param_names: &MethodParameterNames<'_>,
    pool: &mut ConstantPool,
    interner: &mut ConstantPoolInterner,
) -> Result<bool> {
    let mut cursor = ByteCursor::new(&attr.info);
    let count = usize::from(cursor.read_u8()?);
    let mut writer = ByteWriter::with_capacity(attr.info.len());
    writer.write_u8(u8::try_from(count)?);
    let mut changed = false;
    for ordinal in 0..count {
        let name_index = cursor.read_u16()?;
        let access_flags = cursor.read_u16()?;
        let out_name = if let Some(mapped) = param_names
            .by_ordinal
            .get(ordinal)
            .copied()
            .flatten()
            && orig_pool.utf8_str(name_index) != Some(mapped)
        {
            changed = true;
            interner.intern_utf8(pool, mapped)?
        } else {
            name_index
        };
        writer.write_u16(out_name);
        writer.write_u16(access_flags);
    }
    if changed {
        attr.info = writer.into_bytes();
    }
    Ok(changed)
}

struct MapperAdapter<'a, 'b> {
    remapper: &'a BytecodeRemapper<'a>,
    interner: &'b mut ConstantPoolInterner,
}

impl AnnotationSymbolMapper for MapperAdapter<'_, '_> {
    fn remap_descriptor(&self, desc: &str) -> String {
        self.remapper.mapping.remap_descriptor(desc)
    }

    fn remap_enum_const(&self, enum_descriptor: &str, const_name: &str) -> String {
        let Some(owner) = enum_descriptor
            .strip_prefix('L')
            .and_then(|rest| rest.strip_suffix(';'))
        else {
            return const_name.to_owned();
        };
        self.remapper.remap_field_name(owner, const_name)
    }

    fn remap_annotation_element(&self, annotation_descriptor: &str, element_name: &str) -> String {
        self.remapper
            .remap_annotation_element_name(annotation_descriptor, element_name)
    }

    fn remap_string_constant(&self, value: &str) -> Option<String> {
        self.remapper
            .options
            .srg_member_constants
            .as_ref()
            .and_then(|map| map.get(value).cloned())
    }

    fn intern_utf8(&mut self, pool: &mut ConstantPool, value: &str) -> Result<u16> {
        self.interner.intern_utf8(pool, value)
    }
}

fn parse_bootstrap_methods(class: &ClassFile) -> Result<Vec<BootstrapMethod>> {
    for attr in &class.attributes {
        if class.constant_pool.utf8_str(attr.name_index) == Some("BootstrapMethods") {
            return BootstrapMethod::parse_attribute(&attr.info);
        }
    }
    Ok(Vec::new())
}

fn source_file_for_internal_name(internal_name: &str) -> String {
    let base = internal_name.rsplit('/').next().unwrap_or(internal_name);
    let outer = base.split('$').next().unwrap_or(base);
    format!("{outer}.java")
}

fn has_class_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("class"))
}
