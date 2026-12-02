use super::mojang_method_mapping::MojangMethodMapping;
use crate::jar_build::engine::MojangClassMapping;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub(super) fn read_mojang_mappings(
    paths: &[PathBuf],
) -> eyre::Result<BTreeMap<String, MojangClassMapping>> {
    let mut class_names = BTreeMap::new();
    for path in paths {
        let content = fs::read_to_string(path)
            .wrap_err_with(|| format!("Failed to read {}", path.display()))?;
        for line in content.lines() {
            if line.starts_with('#') || line.starts_with(' ') {
                continue;
            }
            if let Some((official, obf_with_colon)) = line.split_once(" -> ") {
                let obf = obf_with_colon.trim_end_matches(':');
                class_names.insert(official.replace('.', "/"), obf.to_string());
            }
        }
    }

    let mut classes = BTreeMap::new();
    for path in paths {
        let content = fs::read_to_string(path)
            .wrap_err_with(|| format!("Failed to read {}", path.display()))?;
        let mut current_official = None::<String>;
        let mut current_obf = None::<String>;
        for line in content.lines() {
            if line.starts_with('#') {
                continue;
            }
            if !line.starts_with(' ') {
                if let Some((official, obf_with_colon)) = line.split_once(" -> ") {
                    let official_slash = official.replace('.', "/");
                    let obf = obf_with_colon.trim_end_matches(':').to_string();
                    classes
                        .entry(official_slash.clone())
                        .or_insert_with(|| MojangClassMapping {
                            official_slash: official_slash.clone(),
                            obf: obf.clone(),
                            fields: BTreeMap::new(),
                            methods: BTreeMap::new(),
                        });
                    current_official = Some(official_slash);
                    current_obf = Some(obf);
                }
                continue;
            }

            let Some(class_name) = &current_official else {
                continue;
            };
            let Some(class_obf) = &current_obf else {
                continue;
            };
            let member = line.trim();
            let Some((left, obf_name)) = member.split_once(" -> ") else {
                continue;
            };
            let class = classes
                .get_mut(class_name)
                .ok_or_else(|| eyre::eyre!("Missing Mojang class mapping for {class_name}"))?;
            if left.contains('(') {
                if let Some((official_name, official_descriptor, obf_descriptor)) =
                    parse_mojang_method_signature(left, &class_names)?
                {
                    class.methods.insert(
                        (obf_name.to_string(), obf_descriptor),
                        MojangMethodMapping {
                            official_name,
                            official_descriptor,
                        },
                    );
                }
            } else if let Some(official_name) = left.split_whitespace().last() {
                class
                    .fields
                    .insert(obf_name.to_string(), official_name.to_string());
            }

            if class.obf != *class_obf {
                eyre::bail!("Conflicting Mojang class mapping for {class_name}");
            }
        }
    }

    Ok(classes)
}

fn parse_mojang_method_signature(
    raw: &str,
    class_names: &BTreeMap<String, String>,
) -> eyre::Result<Option<(String, String, String)>> {
    let signature = strip_mojang_line_numbers(raw);
    let Some(open_paren) = signature.find('(') else {
        return Ok(None);
    };
    let Some(close_paren) = signature.rfind(')') else {
        return Ok(None);
    };
    let before_args = signature[..open_paren].trim();
    let Some((return_type, method_name)) = before_args.rsplit_once(' ') else {
        return Ok(None);
    };
    let args = &signature[open_paren + 1..close_paren];
    let mut official_descriptor = String::from("(");
    let mut obf_descriptor = String::from("(");
    if !args.trim().is_empty() {
        for arg in args.split(',') {
            official_descriptor.push_str(&type_descriptor(arg.trim(), class_names, false)?);
            obf_descriptor.push_str(&type_descriptor(arg.trim(), class_names, true)?);
        }
    }
    official_descriptor.push(')');
    official_descriptor.push_str(&type_descriptor(return_type.trim(), class_names, false)?);
    obf_descriptor.push(')');
    obf_descriptor.push_str(&type_descriptor(return_type.trim(), class_names, true)?);
    Ok(Some((
        method_name.to_string(),
        official_descriptor,
        obf_descriptor,
    )))
}

fn strip_mojang_line_numbers(raw: &str) -> &str {
    let mut remaining = raw;
    for _ in 0..2 {
        let Some((left, right)) = remaining.split_once(':') else {
            return raw;
        };
        if left.chars().all(|character| character.is_ascii_digit()) {
            remaining = right;
        } else {
            return raw;
        }
    }
    remaining
}

fn type_descriptor(
    raw_type: &str,
    class_names: &BTreeMap<String, String>,
    obfuscate_classes: bool,
) -> eyre::Result<String> {
    let mut ty = raw_type.trim();
    let mut array_depth = 0usize;
    while let Some(stripped) = ty.strip_suffix("[]") {
        array_depth += 1;
        ty = stripped;
    }

    let base = match ty {
        "void" => "V".to_string(),
        "boolean" => "Z".to_string(),
        "byte" => "B".to_string(),
        "char" => "C".to_string(),
        "short" => "S".to_string(),
        "int" => "I".to_string(),
        "long" => "J".to_string(),
        "float" => "F".to_string(),
        "double" => "D".to_string(),
        _ => {
            let official_slash = ty.replace('.', "/");
            let mapped = if obfuscate_classes {
                class_names
                    .get(&official_slash)
                    .map_or(official_slash, Clone::clone)
            } else {
                official_slash
            };
            format!("L{mapped};")
        }
    };

    if array_depth == 0 {
        return Ok(base);
    }
    if base == "V" {
        eyre::bail!("Invalid array type: {raw_type}");
    }
    Ok(format!("{}{base}", "[".repeat(array_depth)))
}
