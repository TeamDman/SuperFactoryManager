use super::srg_class_mapping::SrgClassMapping;
use super::srg_method_mapping::SrgMethodMapping;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(super) fn read_srg_member_mappings(
    path: &Path,
) -> eyre::Result<BTreeMap<String, SrgClassMapping>> {
    let content =
        fs::read_to_string(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let mut classes = BTreeMap::new();
    let mut current_official = None::<String>;
    let mut current_method_key = None::<(String, String)>;

    for line in content.lines() {
        if line.trim().is_empty() || line.starts_with("tsrg") {
            continue;
        }
        if !line.starts_with('\t') && !line.starts_with(' ') {
            let parts = line.split_whitespace().collect::<Vec<_>>();
            if parts.len() >= 2 {
                let official = parts[1].to_string();
                current_official = Some(official.clone());
                current_method_key = None;
                classes
                    .entry(official.clone())
                    .or_insert_with(|| SrgClassMapping {
                        fields: BTreeMap::new(),
                        methods: BTreeMap::new(),
                    });
            }
            continue;
        }

        if line.starts_with("\t\t") || line.starts_with("  ") {
            let Some(class_name) = &current_official else {
                continue;
            };
            let Some(method_key) = &current_method_key else {
                continue;
            };
            let parts = line.split_whitespace().collect::<Vec<_>>();
            if parts.len() == 1 && parts[0] == "static" {
                if let Some(method) = classes
                    .get_mut(class_name)
                    .and_then(|class| class.methods.get_mut(method_key))
                {
                    method.is_static = true;
                }
                continue;
            }
            if parts.len() >= 3 {
                let index = parts[0].parse::<usize>().wrap_err_with(|| {
                    format!(
                        "Invalid TSRG parameter index {} in {}",
                        parts[0],
                        path.display()
                    )
                })?;
                let parameter_name = parts[parts.len() - 1].to_string();
                if let Some(method) = classes
                    .get_mut(class_name)
                    .and_then(|class| class.methods.get_mut(method_key))
                {
                    method.parameters.insert(index, parameter_name);
                }
            }
            continue;
        }
        let Some(class_name) = &current_official else {
            continue;
        };
        let parts = line.split_whitespace().collect::<Vec<_>>();
        let class = classes
            .get_mut(class_name)
            .ok_or_else(|| eyre::eyre!("Missing SRG class mapping for {class_name}"))?;
        if parts.len() >= 3 && parts[1].starts_with('(') {
            let method_key = (parts[0].to_string(), parts[1].to_string());
            class.methods.insert(
                method_key.clone(),
                SrgMethodMapping {
                    srg_name: parts[2].to_string(),
                    parameters: BTreeMap::new(),
                    is_static: false,
                },
            );
            current_method_key = Some(method_key);
        } else if parts.len() >= 2 {
            class
                .fields
                .insert(parts[0].to_string(), parts[1].to_string());
            current_method_key = None;
        }
    }

    Ok(classes)
}
