use super::mojang_method_mapping::MojangMethodMapping;
use super::parameter_direction::ParameterDirection;
use super::parchment_data::ParchmentData;
use super::parchment_parameters::ParchmentParameters;
use super::srg_class_mapping::SrgClassMapping;
use super::srg_method_mapping::SrgMethodMapping;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Cursor;
use std::io::Read as _;
use std::path::Path;
use zip::ZipArchive;

pub(super) fn write_parameter_mappings(
    output: &mut String,
    class_name: &str,
    method: &MojangMethodMapping,
    srg_method: &SrgMethodMapping,
    parchment_parameters: Option<&ParchmentParameters>,
    direction: ParameterDirection,
) -> eyre::Result<()> {
    if srg_method.parameters.is_empty() {
        return Ok(());
    }

    let parchment_method = parchment_parameters
        .and_then(|classes| classes.get(class_name))
        .and_then(|methods| {
            methods.get(&(
                method.official_name.clone(),
                method.official_descriptor.clone(),
            ))
        });

    for (index, srg_name) in &srg_method.parameters {
        let parchment_index = if srg_method.is_static {
            *index
        } else {
            index + 1
        };
        let official_name = parchment_method
            .and_then(|parameters| parameters.get(&parchment_index))
            .map_or_else(|| srg_name.clone(), |name| forgegradle_parameter_name(name));
        match direction {
            ParameterDirection::SrgToOfficial => {
                writeln!(output, "\t\t{index} {srg_name} {official_name}")?;
            }
            ParameterDirection::OfficialToSrg => {
                writeln!(output, "\t\t{index} {official_name} {srg_name}")?;
            }
        }
    }

    Ok(())
}

fn forgegradle_parameter_name(name: &str) -> String {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    format!("p{}{}", first.to_uppercase(), chars.collect::<String>())
}

pub(in crate::jar_build::engine) fn read_parchment_parameters(
    path: &Path,
) -> eyre::Result<ParchmentParameters> {
    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .wrap_err_with(|| format!("Failed to open Parchment zip {}", path.display()))?;
    let mut entry = archive
        .by_name("parchment.json")
        .wrap_err_with(|| format!("Parchment zip {} has no parchment.json", path.display()))?;
    let mut content = String::new();
    entry
        .read_to_string(&mut content)
        .wrap_err_with(|| format!("Failed to read parchment.json from {}", path.display()))?;
    let data: ParchmentData = facet_json::from_str(&content)
        .wrap_err_with(|| format!("Failed to parse parchment.json from {}", path.display()))?;

    let mut classes = BTreeMap::new();
    for class in data.classes {
        let mut methods = BTreeMap::new();
        for method in class.methods {
            let parameters = method
                .parameters
                .into_iter()
                .map(|parameter| (parameter.index, parameter.name))
                .collect::<BTreeMap<_, _>>();
            if !parameters.is_empty() {
                methods.insert((method.name, method.descriptor), parameters);
            }
        }
        if !methods.is_empty() {
            classes.insert(class.name, methods);
        }
    }

    Ok(classes)
}

pub(super) fn find_srg_method_mapping<'a>(
    mapping: &'a SrgClassMapping,
    obf_name: &str,
    official_name: &str,
    descriptors: &[String],
) -> Option<&'a SrgMethodMapping> {
    for source_name in [obf_name, official_name] {
        for descriptor in descriptors {
            if let Some(srg_method) = mapping
                .methods
                .get(&(source_name.to_owned(), descriptor.clone()))
            {
                return Some(srg_method);
            }
        }
    }

    for source_name in [obf_name, official_name] {
        let mut candidates = mapping
            .methods
            .iter()
            .filter(|((name, _), _)| name == source_name)
            .map(|(_, srg_method)| srg_method);
        let first = candidates.next();
        if first.is_some() && candidates.next().is_none() {
            return first;
        }
    }

    None
}
