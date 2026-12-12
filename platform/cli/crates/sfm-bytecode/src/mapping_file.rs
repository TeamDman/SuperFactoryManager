use crate::MappingClass;
use crate::MappingField;
use crate::MappingMergeOptions;
use crate::MappingMethod;
use eyre::Context as _;
use eyre::Result;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// In-memory JVM symbol mapping table supporting TSRG, TSRG2, `ProGuard` (`.txt`), and SRG formats.
///
/// Mirrors `net.neoforged.srgutils.IMappingFile` semantics for `reverse`, `remap_class`,
/// `remap_descriptor`, `merge_installer_tools` (`InstallerTools --task MERGE_MAPPING`),
/// and deterministic `write_tsrg2`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MappingFile {
    pub packages: BTreeMap<String, String>,
    pub classes: BTreeMap<String, MappingClass>,
}

impl MappingFile {
    /// Auto-detects the mapping format (`ProGuard`, SRG, TSRG, or TSRG2) and parses `text`.
    ///
    /// # Errors
    /// Returns an error if the mapping syntax is malformed.
    pub fn parse_auto(text: &str) -> Result<Self> {
        let first_non_comment = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'));
        let Some(first) = first_non_comment else {
            return Ok(Self::default());
        };
        if first.starts_with("PK:")
            || first.starts_with("CL:")
            || first.starts_with("FD:")
            || first.starts_with("MD:")
        {
            Self::parse_srg(text)
        } else if first.contains(" -> ") && first.ends_with(':') {
            Self::parse_proguard(text)
        } else {
            Self::parse_tsrg(text)
        }
    }

    /// Parses TSRG v1 or TSRG2 (`tsrg2 left right ...`) mappings.
    ///
    /// # Errors
    /// Returns an error if parameter indices cannot be parsed.
    pub fn parse_tsrg(text: &str) -> Result<Self> {
        let mut packages = BTreeMap::new();
        let mut classes: BTreeMap<String, MappingClass> = BTreeMap::new();
        let mut current_class: Option<String> = None;
        let mut current_method: Option<(String, String)> = None;
        let mut name_count: usize = 2;

        for raw_line in text.lines() {
            let without_cr = raw_line.trim_end_matches('\r');
            let line = without_cr.split('#').next().unwrap_or("").trim_end();
            if line.trim().is_empty() {
                continue;
            }
            if let Some(header_rest) = line.strip_prefix("tsrg2 ") {
                let cols = header_rest.split_whitespace().count();
                if cols >= 2 {
                    name_count = cols;
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("\t\t") {
                parse_tsrg_method_detail(
                    rest,
                    name_count,
                    current_class.as_deref(),
                    current_method.as_ref(),
                    &mut classes,
                )?;
            } else if let Some(rest) = line.strip_prefix('\t') {
                current_method =
                    parse_tsrg_member(rest, name_count, current_class.as_deref(), &mut classes);
            } else {
                current_class = parse_tsrg_top_level(line, &mut packages, &mut classes);
                current_method = None;
            }
        }

        Ok(Self { packages, classes })
    }

    /// Parses Mojang `ProGuard` mappings (`official -> obf`, matching `IMappingFile.load(client.txt)`).
    ///
    /// # Errors
    /// Returns an error if a method signature is malformed.
    pub fn parse_proguard(text: &str) -> Result<Self> {
        let mut classes: BTreeMap<String, MappingClass> = BTreeMap::new();
        let mut current_original: Option<String> = None;

        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                if let Some((left, right)) = line.split_once(" -> ") {
                    let orig = left.trim().replace('.', "/");
                    let mapped = right.trim().trim_end_matches(':').replace('.', "/");
                    classes.entry(orig.clone()).or_insert_with(|| MappingClass {
                        original: orig.clone(),
                        mapped,
                        fields: BTreeMap::new(),
                        methods: BTreeMap::new(),
                    });
                    current_original = Some(orig);
                }
                continue;
            }

            let Some(cls_name) = &current_original else {
                continue;
            };
            let trimmed = line.trim();
            let Some((left, right)) = trimmed.split_once(" -> ") else {
                continue;
            };
            let mapped_name = right.trim();
            let Some(cls) = classes.get_mut(cls_name) else {
                continue;
            };

            if left.contains('(') {
                let sig = strip_proguard_line_numbers(left);
                let Some(open) = sig.find('(') else {
                    continue;
                };
                let Some(close) = sig.rfind(')') else {
                    continue;
                };
                let before = sig[..open].trim();
                let Some((ret_ty, method_name)) = before.rsplit_once(' ') else {
                    continue;
                };
                let args_str = &sig[open + 1..close];
                let mut desc = String::from("(");
                if !args_str.trim().is_empty() {
                    for arg in args_str.split(',') {
                        desc.push_str(&java_type_to_descriptor(arg.trim()));
                    }
                }
                desc.push(')');
                desc.push_str(&java_type_to_descriptor(ret_ty.trim()));
                let key = (method_name.to_owned(), desc.clone());
                cls.methods.entry(key).or_insert_with(|| MappingMethod {
                    original: method_name.to_owned(),
                    descriptor: desc,
                    mapped: mapped_name.to_owned(),
                    is_static: false,
                    parameters: BTreeMap::new(),
                });
            } else if let Some((field_ty, field_name)) = left.trim().rsplit_once(' ') {
                let desc = java_type_to_descriptor(field_ty.trim());
                cls.fields.insert(
                    field_name.to_owned(),
                    MappingField {
                        original: field_name.to_owned(),
                        mapped: mapped_name.to_owned(),
                        descriptor: Some(desc),
                    },
                );
            }
        }

        Ok(Self {
            packages: BTreeMap::new(),
            classes,
        })
    }

    /// Parses legacy SRG (`PK:`, `CL:`, `FD:`, `MD:`) mappings.
    ///
    /// # Errors
    /// Returns an error if a record has an invalid format.
    pub fn parse_srg(text: &str) -> Result<Self> {
        let mut packages = BTreeMap::new();
        let mut classes: BTreeMap<String, MappingClass> = BTreeMap::new();

        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts.first().copied() {
                Some("PK:") if parts.len() >= 3 => {
                    packages.insert(parts[1].to_owned(), parts[2].to_owned());
                }
                Some("CL:") if parts.len() >= 3 => {
                    let orig = parts[1].to_owned();
                    classes.entry(orig.clone()).or_insert_with(|| MappingClass {
                        original: orig,
                        mapped: parts[2].to_owned(),
                        fields: BTreeMap::new(),
                        methods: BTreeMap::new(),
                    });
                }
                Some("FD:") if parts.len() >= 3 => {
                    if let (Some((o_cls, o_fld)), Some((m_cls, m_fld))) =
                        (parts[1].rsplit_once('/'), parts[2].rsplit_once('/'))
                    {
                        let cls = classes
                            .entry(o_cls.to_owned())
                            .or_insert_with(|| MappingClass {
                                original: o_cls.to_owned(),
                                mapped: m_cls.to_owned(),
                                fields: BTreeMap::new(),
                                methods: BTreeMap::new(),
                            });
                        cls.fields.insert(
                            o_fld.to_owned(),
                            MappingField {
                                original: o_fld.to_owned(),
                                mapped: m_fld.to_owned(),
                                descriptor: None,
                            },
                        );
                    }
                }
                Some("MD:") if parts.len() >= 5 => {
                    if let (Some((o_cls, o_mtd)), Some((m_cls, m_mtd))) =
                        (parts[1].rsplit_once('/'), parts[3].rsplit_once('/'))
                    {
                        let cls = classes
                            .entry(o_cls.to_owned())
                            .or_insert_with(|| MappingClass {
                                original: o_cls.to_owned(),
                                mapped: m_cls.to_owned(),
                                fields: BTreeMap::new(),
                                methods: BTreeMap::new(),
                            });
                        let desc = parts[2].to_owned();
                        cls.methods.insert(
                            (o_mtd.to_owned(), desc.clone()),
                            MappingMethod {
                                original: o_mtd.to_owned(),
                                descriptor: desc,
                                mapped: m_mtd.to_owned(),
                                is_static: false,
                                parameters: BTreeMap::new(),
                            },
                        );
                    }
                }
                _ => {}
            }
        }
        Ok(Self { packages, classes })
    }

    /// Reverses mapping direction (`original <-> mapped`), remapping field/method descriptors.
    #[must_use]
    pub fn reverse(&self) -> Self {
        let mut packages = BTreeMap::new();
        for (orig, mapped) in &self.packages {
            packages.insert(mapped.clone(), orig.clone());
        }

        let mut classes = BTreeMap::new();
        for cls in self.classes.values() {
            let mut fields = BTreeMap::new();
            for field in cls.fields.values() {
                let mapped_desc = field
                    .descriptor
                    .as_deref()
                    .map(|desc| self.remap_descriptor(desc));
                fields.insert(
                    field.mapped.clone(),
                    MappingField {
                        original: field.mapped.clone(),
                        mapped: field.original.clone(),
                        descriptor: mapped_desc,
                    },
                );
            }
            let mut methods = BTreeMap::new();
            for method in cls.methods.values() {
                let mapped_desc = self.remap_descriptor(&method.descriptor);
                let params = method
                    .parameters
                    .iter()
                    .map(|(&idx, (orig, mapped))| (idx, (mapped.clone(), orig.clone())))
                    .collect();
                methods.insert(
                    (method.mapped.clone(), mapped_desc.clone()),
                    MappingMethod {
                        original: method.mapped.clone(),
                        descriptor: mapped_desc,
                        mapped: method.original.clone(),
                        is_static: method.is_static,
                        parameters: params,
                    },
                );
            }
            classes.insert(
                cls.mapped.clone(),
                MappingClass {
                    original: cls.mapped.clone(),
                    mapped: cls.original.clone(),
                    fields,
                    methods,
                },
            );
        }

        Self { packages, classes }
    }

    /// Remaps an internal class name (`a/b$c`), falling back recursively to outer classes on `$`.
    #[must_use]
    pub fn remap_class(&self, internal_name: &str) -> String {
        if let Some(cls) = self.classes.get(internal_name) {
            return cls.mapped.clone();
        }
        if let Some((outer, inner)) = internal_name.rsplit_once('$') {
            return format!("{}${inner}", self.remap_class(outer));
        }
        internal_name.to_owned()
    }

    #[must_use]
    pub fn remap_package(&self, pkg: &str) -> String {
        self.packages
            .get(pkg)
            .cloned()
            .unwrap_or_else(|| pkg.to_owned())
    }

    /// Remaps every `L...;` class reference inside a JVM field or method descriptor.
    #[must_use]
    pub fn remap_descriptor(&self, descriptor: &str) -> String {
        let bytes = descriptor.as_bytes();
        let mut out = String::with_capacity(descriptor.len());
        let mut i = 0_usize;
        while i < bytes.len() {
            if bytes[i] == b'L'
                && let Some(semi_rel) = bytes[i + 1..].iter().position(|&b| b == b';')
            {
                let start = i + 1;
                let end = start + semi_rel;
                let cls = &descriptor[start..end];
                out.push('L');
                out.push_str(&self.remap_class(cls));
                out.push(';');
                i = end + 1;
                continue;
            }
            out.push(bytes[i] as char);
            i += 1;
        }
        out
    }

    /// Equivalent to `InstallerTools --task MERGE_MAPPING`: renames `self`'s mapped targets
    /// using `right` looked up by `self`'s original (`obf`) names.
    #[must_use]
    pub fn merge_installer_tools(&self, right: &Self, options: MappingMergeOptions) -> Self {
        let mut packages = BTreeMap::new();
        for orig in self.packages.keys() {
            packages.insert(orig.clone(), right.remap_package(orig));
        }

        let mut classes = BTreeMap::new();
        for cls in self.classes.values() {
            let right_cls = right.classes.get(&cls.original);
            let mapped_cls = if options.classes() {
                right.remap_class(&cls.original)
            } else {
                cls.mapped.clone()
            };

            let mut fields = BTreeMap::new();
            for field in cls.fields.values() {
                let mapped_field = if options.fields() {
                    right_cls
                        .map_or(field.mapped.as_str(), |rc| rc.remap_field(&field.original))
                        .to_owned()
                } else {
                    field.mapped.clone()
                };
                fields.insert(
                    field.original.clone(),
                    MappingField {
                        original: field.original.clone(),
                        mapped: mapped_field,
                        descriptor: field.descriptor.clone(),
                    },
                );
            }

            let mut methods = BTreeMap::new();
            for method in cls.methods.values() {
                let right_mtd = right_cls.and_then(|rc| {
                    rc.methods
                        .get(&(method.original.clone(), method.descriptor.clone()))
                });
                let mapped_method = if options.methods() {
                    right_cls
                        .map_or(method.mapped.as_str(), |rc| {
                            rc.remap_method(&method.original, &method.descriptor)
                        })
                        .to_owned()
                } else {
                    method.mapped.clone()
                };
                let parameters = method
                    .parameters
                    .iter()
                    .map(|(&idx, (orig_p, mapped_p))| {
                        let new_mapped = if options.params() {
                            right_mtd
                                .and_then(|rm| rm.parameters.get(&idx))
                                .map_or_else(|| mapped_p.clone(), |(_, rp)| rp.clone())
                        } else {
                            mapped_p.clone()
                        };
                        (idx, (orig_p.clone(), new_mapped))
                    })
                    .collect();
                methods.insert(
                    (method.original.clone(), method.descriptor.clone()),
                    MappingMethod {
                        original: method.original.clone(),
                        descriptor: method.descriptor.clone(),
                        mapped: mapped_method,
                        is_static: method.is_static,
                        parameters,
                    },
                );
            }

            classes.insert(
                cls.original.clone(),
                MappingClass {
                    original: cls.original.clone(),
                    mapped: mapped_cls,
                    fields,
                    methods,
                },
            );
        }

        Self { packages, classes }
    }

    /// Merges two mapping files additively (`self` takes precedence; used when combining
    /// SFM `official_to_srg.tsrg` + `compileJava-mappings.tsrg`).
    pub fn merge_additive(&mut self, other: &Self) {
        for (orig, mapped) in &other.packages {
            self.packages
                .entry(orig.clone())
                .or_insert_with(|| mapped.clone());
        }
        for (orig, other_cls) in &other.classes {
            let entry = self
                .classes
                .entry(orig.clone())
                .or_insert_with(|| MappingClass {
                    original: other_cls.original.clone(),
                    mapped: other_cls.mapped.clone(),
                    fields: BTreeMap::new(),
                    methods: BTreeMap::new(),
                });
            for (k, field) in &other_cls.fields {
                entry
                    .fields
                    .entry(k.clone())
                    .or_insert_with(|| field.clone());
            }
            for (k, method) in &other_cls.methods {
                entry
                    .methods
                    .entry(k.clone())
                    .or_insert_with(|| method.clone());
            }
        }
    }

    /// Returns the set of all original internal class names declared in this mapping file.
    #[must_use]
    pub fn original_class_names(&self) -> BTreeSet<String> {
        self.classes.keys().cloned().collect()
    }

    /// Serializes this mapping file in canonical `TSRG2` format (`tsrg2 left right`).
    #[must_use]
    pub fn write_tsrg2(&self) -> String {
        let mut out = String::with_capacity(self.classes.len() * 128);
        out.push_str("tsrg2 left right\n");
        for (orig, mapped) in &self.packages {
            let _ = writeln!(out, "{orig}/ {mapped}/");
        }
        for cls in self.classes.values() {
            let _ = writeln!(out, "{} {}", cls.original, cls.mapped);
            for field in cls.fields.values() {
                if let Some(desc) = &field.descriptor {
                    let _ = writeln!(out, "\t{} {desc} {}", field.original, field.mapped);
                } else {
                    let _ = writeln!(out, "\t{} {}", field.original, field.mapped);
                }
            }
            for method in cls.methods.values() {
                let _ = writeln!(
                    out,
                    "\t{} {} {}",
                    method.original, method.descriptor, method.mapped
                );
                if method.is_static {
                    out.push_str("\t\tstatic\n");
                }
                for (index, (orig_p, mapped_p)) in &method.parameters {
                    let _ = writeln!(out, "\t\t{index} {orig_p} {mapped_p}");
                }
            }
        }
        out
    }
}

fn parse_tsrg_method_detail(
    rest: &str,
    name_count: usize,
    current_class: Option<&str>,
    current_method: Option<&(String, String)>,
    classes: &mut BTreeMap<String, MappingClass>,
) -> Result<()> {
    let (Some(cls_name), Some(mtd_key)) = (current_class, current_method) else {
        return Ok(());
    };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() == 1 && parts[0] == "static" {
        if let Some(mtd) = classes
            .get_mut(cls_name)
            .and_then(|cls| cls.methods.get_mut(mtd_key))
        {
            mtd.is_static = true;
        }
    } else if parts.len() == name_count + 1 {
        let index: usize = parts[0]
            .parse()
            .wrap_err_with(|| format!("Invalid TSRG2 parameter index '{}'", parts[0]))?;
        if let Some(mtd) = classes
            .get_mut(cls_name)
            .and_then(|cls| cls.methods.get_mut(mtd_key))
        {
            mtd.parameters
                .insert(index, (parts[1].to_owned(), parts[2].to_owned()));
        }
    }
    Ok(())
}

fn parse_tsrg_member(
    rest: &str,
    name_count: usize,
    current_class: Option<&str>,
    classes: &mut BTreeMap<String, MappingClass>,
) -> Option<(String, String)> {
    let cls_name = current_class?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let cls = classes.get_mut(cls_name)?;
    if parts.len() == name_count {
        cls.fields.insert(
            parts[0].to_owned(),
            MappingField {
                original: parts[0].to_owned(),
                descriptor: None,
                mapped: parts[1].to_owned(),
            },
        );
        None
    } else if parts.len() == name_count + 1 {
        if parts[1].starts_with('(') {
            let key = (parts[0].to_owned(), parts[1].to_owned());
            cls.methods.insert(
                key.clone(),
                MappingMethod {
                    original: parts[0].to_owned(),
                    descriptor: parts[1].to_owned(),
                    mapped: parts[2].to_owned(),
                    is_static: false,
                    parameters: BTreeMap::new(),
                },
            );
            Some(key)
        } else {
            cls.fields.insert(
                parts[0].to_owned(),
                MappingField {
                    original: parts[0].to_owned(),
                    descriptor: Some(parts[1].to_owned()),
                    mapped: parts[2].to_owned(),
                },
            );
            None
        }
    } else {
        None
    }
}

fn parse_tsrg_top_level(
    line: &str,
    packages: &mut BTreeMap<String, String>,
    classes: &mut BTreeMap<String, MappingClass>,
) -> Option<String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 2 {
        return None;
    }
    if let (Some(orig_pkg), Some(mapped_pkg)) =
        (parts[0].strip_suffix('/'), parts[1].strip_suffix('/'))
    {
        packages.insert(orig_pkg.to_owned(), mapped_pkg.to_owned());
        None
    } else {
        let orig = parts[0].to_owned();
        classes.entry(orig.clone()).or_insert_with(|| MappingClass {
            original: orig.clone(),
            mapped: parts[1].to_owned(),
            fields: BTreeMap::new(),
            methods: BTreeMap::new(),
        });
        Some(orig)
    }
}

fn strip_proguard_line_numbers(raw: &str) -> &str {
    let mut rest = raw.trim();
    for _ in 0..2 {
        let Some((left, right)) = rest.split_once(':') else {
            return raw.trim();
        };
        if !left.is_empty() && left.bytes().all(|b| b.is_ascii_digit()) {
            rest = right;
        } else {
            return raw.trim();
        }
    }
    rest
}

fn java_type_to_descriptor(raw: &str) -> String {
    let mut ty = raw.trim();
    let mut dims = 0_usize;
    while let Some(stripped) = ty.strip_suffix("[]") {
        dims += 1;
        ty = stripped;
    }
    let base = match ty {
        "void" => "V".to_owned(),
        "boolean" => "Z".to_owned(),
        "byte" => "B".to_owned(),
        "char" => "C".to_owned(),
        "short" => "S".to_owned(),
        "int" => "I".to_owned(),
        "long" => "J".to_owned(),
        "float" => "F".to_owned(),
        "double" => "D".to_owned(),
        other => format!("L{};", other.replace('.', "/")),
    };
    if dims == 0 {
        base
    } else {
        format!("{}{base}", "[".repeat(dims))
    }
}
