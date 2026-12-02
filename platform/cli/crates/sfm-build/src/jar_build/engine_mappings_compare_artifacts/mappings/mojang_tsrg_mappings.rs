use super::mojang_mapping_reader::read_mojang_mappings;
use super::parameter_direction::ParameterDirection;
use super::parameter_mappings::find_srg_method_mapping;
use super::parameter_mappings::write_parameter_mappings;
use super::parchment_parameters::ParchmentParameters;
use super::srg_mapping_reader::read_srg_member_mappings;
use eyre::Context as _;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn generate_mojang_tsrg_mappings(
    merged_mcp_mappings: &Path,
    mojang_mapping_paths: &[PathBuf],
    parchment_parameters: Option<&ParchmentParameters>,
    obf_to_official_output: &Path,
    srg_to_official_output: &Path,
    official_to_srg_output: &Path,
) -> eyre::Result<()> {
    let mojang = read_mojang_mappings(mojang_mapping_paths)?;
    let srg = read_srg_member_mappings(merged_mcp_mappings)?;

    let mut obf_to_official = String::from("tsrg2 left right\n");
    let mut srg_to_official = String::from("tsrg2 left right\n");
    let mut official_to_srg = String::from("tsrg2 left right\n");

    for class in mojang.values() {
        writeln!(obf_to_official, "{} {}", class.obf, class.official_slash)?;
        writeln!(
            srg_to_official,
            "{} {}",
            class.official_slash, class.official_slash
        )?;
        writeln!(
            official_to_srg,
            "{} {}",
            class.official_slash, class.official_slash
        )?;

        let srg_class = srg.get(&class.official_slash);
        for (obf_name, official_name) in &class.fields {
            writeln!(obf_to_official, "\t{obf_name} {official_name}")?;
            if let Some(srg_name) = srg_class.and_then(|mapping| mapping.fields.get(obf_name)) {
                writeln!(srg_to_official, "\t{srg_name} {official_name}")?;
                writeln!(official_to_srg, "\t{official_name} {srg_name}")?;
            }
        }

        for ((obf_name, obf_descriptor), method) in &class.methods {
            writeln!(
                obf_to_official,
                "\t{} {} {}",
                obf_name, obf_descriptor, method.official_name
            )?;
            let candidate_descriptors =
                [obf_descriptor.clone(), method.official_descriptor.clone()];
            if let Some(srg_method) = srg_class.and_then(|mapping| {
                find_srg_method_mapping(
                    mapping,
                    obf_name,
                    &method.official_name,
                    &candidate_descriptors,
                )
            }) {
                writeln!(
                    srg_to_official,
                    "\t{} {} {}",
                    srg_method.srg_name, method.official_descriptor, method.official_name
                )?;
                write_parameter_mappings(
                    &mut srg_to_official,
                    &class.official_slash,
                    method,
                    srg_method,
                    parchment_parameters,
                    ParameterDirection::SrgToOfficial,
                )?;
                writeln!(
                    official_to_srg,
                    "\t{} {} {}",
                    method.official_name, method.official_descriptor, srg_method.srg_name
                )?;
                write_parameter_mappings(
                    &mut official_to_srg,
                    &class.official_slash,
                    method,
                    srg_method,
                    parchment_parameters,
                    ParameterDirection::OfficialToSrg,
                )?;
            }
        }
    }

    if let Some(parent) = obf_to_official_output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(obf_to_official_output, obf_to_official)
        .wrap_err_with(|| format!("Failed to write {}", obf_to_official_output.display()))?;
    fs::write(srg_to_official_output, srg_to_official)
        .wrap_err_with(|| format!("Failed to write {}", srg_to_official_output.display()))?;
    fs::write(official_to_srg_output, official_to_srg)
        .wrap_err_with(|| format!("Failed to write {}", official_to_srg_output.display()))?;
    Ok(())
}
