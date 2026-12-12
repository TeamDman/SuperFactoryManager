use crate::AccessModifier;
use crate::AccessTarget;
use crate::AccessTransformation;
use crate::ClassFile;
use crate::ConstantEntry;
use crate::FinalState;
use crate::InnerClassEntry;
use crate::JarArchive;
use crate::rewrite_invokespecial_in_code;
use eyre::Context as _;
use eyre::Result;
use eyre::ensure;
use rayon::prelude::IntoParallelRefMutIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

const ACC_PRIVATE: u16 = 0x0002;

/// Parsed collection of Forge/NeoForge `accesstransformer.cfg` rules supporting
/// class, inner-class, field, method, `*` field-wildcard, and `*()` method-wildcard
/// directives plus `invokespecial` -> `invokevirtual` rewriting for widened private methods.
#[derive(Debug, Default, Clone)]
pub struct AccessTransformerSet {
    /// Keyed by JVM internal class name (`net/minecraft/world/level/Level`).
    per_class: BTreeMap<String, BTreeMap<AccessTarget, AccessTransformation>>,
}

impl AccessTransformerSet {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.per_class.is_empty()
    }

    #[must_use]
    pub fn targeted_class_count(&self) -> usize {
        self.per_class.len()
    }

    #[must_use]
    pub fn contains_class(&self, internal_name: &str) -> bool {
        self.per_class.contains_key(internal_name)
    }

    /// Parses an `AccessTransformer` configuration file and merges its rules into `self`.
    ///
    /// # Errors
    /// Returns an error if any non-empty, non-comment line has an invalid modifier,
    /// class name, or method descriptor.
    pub fn load_str(&mut self, text: &str, origin: &str) -> Result<()> {
        for (line_idx, raw_line) in text.lines().enumerate() {
            let line_no = line_idx + 1;
            let without_comment = raw_line.split('#').next().unwrap_or("");
            let parts: Vec<&str> = without_comment.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            ensure!(
                parts.len() >= 2,
                "Invalid AT line {origin}:{line_no}: expected '<modifier> <class> [<member>]'"
            );

            let transformation = parse_transformation(parts[0], origin, line_no)?;
            let dot_class = parts[1];
            ensure!(
                !dot_class.is_empty() && !dot_class.starts_with('.') && !dot_class.ends_with('.'),
                "Invalid AT class name '{dot_class}' at {origin}:{line_no}"
            );
            let internal_class = dot_class.replace('.', "/");

            if parts.len() == 2 {
                self.insert_rule(internal_class.clone(), AccessTarget::Class, transformation);
                if let Some((parent, _)) = internal_class.rsplit_once('$') {
                    self.insert_rule(
                        parent.to_owned(),
                        AccessTarget::InnerClass(internal_class),
                        transformation,
                    );
                }
            } else {
                let member = parts[2];
                let target = if member == "*" {
                    AccessTarget::WildcardFields
                } else if member == "*()" {
                    AccessTarget::WildcardMethods
                } else if let Some(paren) = member.find('(') {
                    let name = &member[..paren];
                    let desc = member[paren..].replace('.', "/");
                    ensure!(
                        !name.is_empty() && desc.contains(')'),
                        "Invalid AT method target '{member}' at {origin}:{line_no}"
                    );
                    AccessTarget::Method {
                        name: name.to_owned(),
                        descriptor: desc,
                    }
                } else {
                    ensure!(
                        !member.is_empty(),
                        "Invalid AT field target at {origin}:{line_no}"
                    );
                    AccessTarget::Field(member.to_owned())
                };
                self.insert_rule(internal_class, target, transformation);
            }
        }
        Ok(())
    }

    fn insert_rule(
        &mut self,
        internal_class: String,
        target: AccessTarget,
        transformation: AccessTransformation,
    ) {
        self.per_class
            .entry(internal_class)
            .or_default()
            .entry(target)
            .and_modify(|existing| *existing = existing.merge(transformation))
            .or_insert(transformation);
    }

    /// Applies matching AT rules to a single parsed [`ClassFile`] in place.
    ///
    /// Returns `true` if the class had matching rules and was transformed.
    ///
    /// # Errors
    /// Returns an error if `InnerClasses` or `Code` attribute decoding/rewriting fails.
    pub fn transform_class_file(&self, class: &mut ClassFile) -> Result<bool> {
        let Some(this_name) = class.this_class_name().map(str::to_owned) else {
            return Ok(false);
        };
        let Some(rules) = self.per_class.get(&this_name) else {
            return Ok(false);
        };

        let mut modified = false;
        let mut private_changed: BTreeSet<(String, String)> = BTreeSet::new();

        // 1. Class-level access flags + self InnerClasses entry.
        if let Some(&tx) = rules.get(&AccessTarget::Class) {
            let updated = tx.apply_to_flags(class.access_flags);
            if updated != class.access_flags {
                class.access_flags = updated;
                modified = true;
            }
            if update_inner_class_flags(class, &this_name, tx)? {
                modified = true;
            }
        }

        // 2. InnerClass targets for nested classes declared inside this outer class.
        for (target, &tx) in rules {
            if let AccessTarget::InnerClass(inner_name) = target
                && update_inner_class_flags(class, inner_name, tx)?
            {
                modified = true;
            }
        }

        // 3. Field wildcards + exact fields.
        let wildcard_field = rules.get(&AccessTarget::WildcardFields).copied();
        for field in &mut class.fields {
            let mut flags = field.access_flags;
            if let Some(tx) = wildcard_field {
                flags = tx.apply_to_flags(flags);
            }
            if let Some(name) = class.constant_pool.utf8_str(field.name_index)
                && let Some(&tx) = rules.get(&AccessTarget::Field(name.to_owned()))
            {
                flags = tx.apply_to_flags(flags);
            }
            if flags != field.access_flags {
                field.access_flags = flags;
                modified = true;
            }
        }

        // 4. Method wildcards + exact methods (tracking private -> non-private transitions).
        let wildcard_method = rules.get(&AccessTarget::WildcardMethods).copied();
        for method in &mut class.methods {
            let was_private = (method.access_flags & ACC_PRIVATE) == ACC_PRIVATE;
            let mut flags = method.access_flags;
            if let Some(tx) = wildcard_method {
                flags = tx.apply_to_flags(flags);
            }
            let name = class
                .constant_pool
                .utf8_str(method.name_index)
                .map(str::to_owned);
            let desc = class
                .constant_pool
                .utf8_str(method.descriptor_index)
                .map(str::to_owned);
            if let (Some(name), Some(desc)) = (&name, &desc)
                && let Some(&tx) = rules.get(&AccessTarget::Method {
                    name: name.clone(),
                    descriptor: desc.clone(),
                })
            {
                flags = tx.apply_to_flags(flags);
            }
            if flags != method.access_flags {
                method.access_flags = flags;
                modified = true;
                if was_private
                    && (flags & ACC_PRIVATE) == 0
                    && let (Some(name), Some(desc)) = (name, desc)
                    && name != "<init>"
                {
                    private_changed.insert((name, desc));
                }
            }
        }

        // 5. Rewrite INVOKESPECIAL -> INVOKEVIRTUAL for widened private methods in this class.
        if !private_changed.is_empty() {
            let matching_cp_indices: BTreeSet<u16> = collect_matching_methodref_indices(
                &class.constant_pool,
                &this_name,
                &private_changed,
            );
            if !matching_cp_indices.is_empty() {
                for method in &mut class.methods {
                    for attr in &mut method.attributes {
                        if class.constant_pool.utf8_str(attr.name_index) == Some("Code") {
                            let count = rewrite_invokespecial_in_code(&mut attr.info, |cp_idx| {
                                matching_cp_indices.contains(&cp_idx)
                            })?;
                            if count > 0 {
                                modified = true;
                            }
                        }
                    }
                }
            }
        }

        Ok(modified)
    }

    /// Transforms all targeted `.class` entries in `archive` in parallel across CPU cores.
    ///
    /// Returns the number of class entries modified.
    ///
    /// # Errors
    /// Returns an error if any targeted `.class` fails parsing, transformation, or serialization.
    pub fn transform_archive(&self, archive: &mut JarArchive) -> Result<usize> {
        if self.is_empty() {
            return Ok(0);
        }
        let counts: Vec<Result<usize>> = archive
            .entries
            .par_iter_mut()
            .map(|entry| {
                let Some(internal) = entry.name.strip_suffix(".class") else {
                    return Ok(0);
                };
                if !self.contains_class(internal) {
                    return Ok(0);
                }
                let mut class = ClassFile::parse(&entry.bytes)
                    .wrap_err_with(|| format!("Failed to parse {} for AT transform", entry.name))?;
                if self.transform_class_file(&mut class)? {
                    entry.bytes = class.to_bytes().wrap_err_with(|| {
                        format!("Failed to serialize {} after AT transform", entry.name)
                    })?;
                    Ok(1)
                } else {
                    Ok(0)
                }
            })
            .collect();

        let mut total = 0_usize;
        for count in counts {
            total += count?;
        }
        Ok(total)
    }
}

fn parse_transformation(raw: &str, origin: &str, line_no: usize) -> Result<AccessTransformation> {
    let (modifier_str, final_state) = if let Some(prefix) = raw.strip_suffix("-f") {
        (prefix, FinalState::RemoveFinal)
    } else if let Some(prefix) = raw.strip_suffix("+f") {
        (prefix, FinalState::MakeFinal)
    } else {
        (raw, FinalState::Leave)
    };
    let modifier = match modifier_str {
        "public" => AccessModifier::Public,
        "protected" => AccessModifier::Protected,
        "default" => AccessModifier::Default,
        "private" => AccessModifier::Private,
        _ => {
            return Err(eyre::eyre!(
                "Invalid AT modifier '{raw}' at {origin}:{line_no}"
            ));
        }
    };
    Ok(AccessTransformation {
        modifier,
        final_state,
    })
}

fn update_inner_class_flags(
    class: &mut ClassFile,
    target_inner_name: &str,
    tx: AccessTransformation,
) -> Result<bool> {
    let mut changed = false;
    for attr in &mut class.attributes {
        if class.constant_pool.utf8_str(attr.name_index) != Some("InnerClasses") {
            continue;
        }
        let mut entries = InnerClassEntry::parse_attribute(&attr.info)?;
        let mut attr_changed = false;
        for entry in &mut entries {
            if class.constant_pool.class_name(entry.inner_class_info_index)
                == Some(target_inner_name)
            {
                let updated = tx.apply_to_flags(entry.inner_class_access_flags);
                if updated != entry.inner_class_access_flags {
                    entry.inner_class_access_flags = updated;
                    attr_changed = true;
                }
            }
        }
        if attr_changed {
            attr.info = InnerClassEntry::write_attribute(&entries)?;
            changed = true;
        }
    }
    Ok(changed)
}

fn collect_matching_methodref_indices(
    pool: &crate::ConstantPool,
    this_class: &str,
    private_changed: &BTreeSet<(String, String)>,
) -> BTreeSet<u16> {
    let mut indices = BTreeSet::new();
    for (idx, entry) in pool.entries().iter().enumerate() {
        let (ConstantEntry::Methodref {
            class_index,
            name_and_type_index,
        }
        | ConstantEntry::InterfaceMethodref {
            class_index,
            name_and_type_index,
        }) = entry
        else {
            continue;
        };
        if pool.class_name(*class_index) != Some(this_class) {
            continue;
        }
        if let Some((name, desc)) = pool.name_and_type(*name_and_type_index)
            && private_changed.contains(&(name.to_owned(), desc.to_owned()))
            && let Ok(cp_idx) = u16::try_from(idx)
        {
            indices.insert(cp_idx);
        }
    }
    indices
}
