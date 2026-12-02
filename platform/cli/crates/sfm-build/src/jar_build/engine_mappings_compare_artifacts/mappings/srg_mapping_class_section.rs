use super::srg_to_named_mapping_file::remap_descriptor_classes;
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Debug)]
pub(super) struct SrgMappingClassSection<'a> {
    pub(super) srg_class: &'a str,
    pub(super) named_class: &'a str,
    member_lines: Vec<&'a str>,
}

pub(super) fn collect_srg_mapping_class_sections(content: &str) -> Vec<SrgMappingClassSection<'_>> {
    let mut sections = Vec::new();
    let mut current: Option<SrgMappingClassSection<'_>> = None;
    for line in content.lines() {
        if line.trim().is_empty() || line.starts_with("tsrg") {
            continue;
        }
        if !line.starts_with('\t') && !line.starts_with(' ') {
            let parts = line.split_whitespace().collect::<Vec<_>>();
            if let [srg_class, named_class] = parts.as_slice() {
                if let Some(section) = current.take() {
                    sections.push(section);
                }
                current = Some(SrgMappingClassSection {
                    srg_class,
                    named_class,
                    member_lines: Vec::new(),
                });
            }
            continue;
        }
        if let Some(section) = current.as_mut() {
            section.member_lines.push(line);
        }
    }
    if let Some(section) = current {
        sections.push(section);
    }
    sections
}

pub(super) fn render_srg_mapping_class_section(
    section: &SrgMappingClassSection<'_>,
    class_mappings: &BTreeMap<String, String>,
) -> eyre::Result<String> {
    let mut output = String::new();
    writeln!(output, "CL: {} {}", section.srg_class, section.named_class)?;
    for line in &section.member_lines {
        if line.starts_with("\t\t") || line.starts_with("  ") {
            continue;
        }

        let parts = line.split_whitespace().collect::<Vec<_>>();
        match parts.as_slice() {
            [srg, named] => {
                writeln!(
                    output,
                    "FD: {}/{} {}/{}",
                    section.srg_class, srg, section.named_class, named
                )?;
            }
            [srg, descriptor, named] => {
                let named_descriptor = remap_descriptor_classes(descriptor, class_mappings);
                writeln!(
                    output,
                    "MD: {}/{} {} {}/{} {}",
                    section.srg_class,
                    srg,
                    descriptor,
                    section.named_class,
                    named,
                    named_descriptor
                )?;
            }
            _ => {}
        }
    }
    Ok(output)
}
