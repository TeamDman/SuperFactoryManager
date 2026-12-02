use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_sources::jar_manifest::manifest_attribute;
use crate::jar_build::engine::engine_sources::zip_archives::read_zip_entry;
use eyre::Context;
use eyre::Result;
use std::path::Path;
use tracing::instrument;

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(universal = %forge_universal_jar.display())
)]
pub(super) fn forge_runtime_manifest(forge_universal_jar: &Path) -> Result<Vec<u8>> {
    let manifest = read_zip_entry(forge_universal_jar, "META-INF/MANIFEST.MF")?;
    let manifest = String::from_utf8(manifest).wrap_err_with(|| {
        format!(
            "Forge universal manifest was not UTF-8: {}",
            forge_universal_jar.display()
        )
    })?;
    let normalized = manifest.replace("\r\n", "\n");
    let sections = normalized.split("\n\n").collect::<Vec<_>>();
    let main_section = sections
        .first()
        .copied()
        .ok_or_else(|| eyre::eyre!("Forge universal manifest was empty"))?;
    let required_sections = [
        "net/minecraftforge/fml/loading/",
        "net/minecraftforge/versions/forge/",
        "net/minecraftforge/versions/mcp/",
    ];
    let mut output_sections = vec![strip_manifest_digests(main_section)];

    for required in required_sections {
        let Some(section) = sections
            .iter()
            .copied()
            .find(|section| manifest_section_name(section) == Some(required))
        else {
            if manifest_attribute(&manifest, "FML-System-Mods").as_deref() == Some("forge") {
                let output_sections = sections
                    .iter()
                    .copied()
                    .map(strip_manifest_digests)
                    .filter(|section| !section.trim().is_empty())
                    .collect::<Vec<_>>();
                return Ok(format!("{}\r\n\r\n", output_sections.join("\r\n\r\n")).into_bytes());
            }
            eyre::bail!(
                "Forge universal manifest {} did not contain package section {required}",
                forge_universal_jar.display()
            );
        };
        output_sections.push(strip_manifest_digests(section));
    }

    Ok(format!("{}\r\n\r\n", output_sections.join("\r\n\r\n")).into_bytes())
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "debug", skip_all, fields(input = %input.display()))]
pub(super) fn minecraft_runtime_manifest(input: &Path) -> Result<Vec<u8>> {
    let manifest = match read_zip_entry(input, "META-INF/MANIFEST.MF") {
        Ok(manifest) => String::from_utf8(manifest).wrap_err_with(|| {
            format!(
                "Minecraft runtime manifest was not UTF-8: {}",
                input.display()
            )
        })?,
        Err(_) => "Manifest-Version: 1.0\n".to_string(),
    };
    let normalized = manifest.replace("\r\n", "\n");
    let sections = normalized
        .split("\n\n")
        .map(strip_manifest_digests)
        .map(|section| strip_manifest_attribute(&section, "FML-System-Mods"))
        .filter(|section| !section.trim().is_empty())
        .collect::<Vec<_>>();
    Ok(format!("{}\r\n\r\n", sections.join("\r\n\r\n")).into_bytes())
}

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(universal = %neoforge_universal_jar.display())
)]
pub(super) fn neoforge_runtime_manifest(neoforge_universal_jar: &Path) -> Result<Vec<u8>> {
    let manifest = read_zip_entry(neoforge_universal_jar, "META-INF/MANIFEST.MF")?;
    let manifest = String::from_utf8(manifest).wrap_err_with(|| {
        format!(
            "NeoForge universal manifest was not UTF-8: {}",
            neoforge_universal_jar.display()
        )
    })?;
    if manifest_attribute(&manifest, "FML-System-Mods").as_deref() != Some("neoforge") {
        eyre::bail!(
            "NeoForge universal manifest {} did not declare FML-System-Mods: neoforge",
            neoforge_universal_jar.display()
        );
    }
    let normalized = manifest.replace("\r\n", "\n");
    let output_sections = normalized
        .split("\n\n")
        .map(strip_manifest_digests)
        .filter(|section| !section.trim().is_empty())
        .collect::<Vec<_>>();

    Ok(format!("{}\r\n\r\n", output_sections.join("\r\n\r\n")).into_bytes())
}

#[instrument(
    target = ENGINE_TRACE_TARGET,
    level = "debug",
    skip_all,
    fields(universal = %neoforge_universal_jar.display())
)]
pub(in crate::jar_build::engine) fn neoforge_requires_split_runtime(
    neoforge_universal_jar: &Path,
) -> Result<bool> {
    let manifest = read_zip_entry(neoforge_universal_jar, "META-INF/MANIFEST.MF")?;
    let manifest = String::from_utf8(manifest).wrap_err_with(|| {
        format!(
            "NeoForge universal manifest was not UTF-8: {}",
            neoforge_universal_jar.display()
        )
    })?;
    Ok(
        manifest_attribute(&manifest, "FML-System-Mods").as_deref() == Some("neoforge")
            && !manifest.contains("\nName: net/neoforged/neoforge/versions/neoform/"),
    )
}

fn manifest_section_name(section: &str) -> Option<&str> {
    section.lines().next()?.strip_prefix("Name: ")
}

fn strip_manifest_digests(section: &str) -> String {
    let mut output = Vec::new();
    let mut dropping_attribute = false;
    for line in section.lines() {
        if line.starts_with(' ') {
            if !dropping_attribute {
                output.push(line);
            }
            continue;
        }
        dropping_attribute = line.contains("-Digest:");
        if !dropping_attribute {
            output.push(line);
        }
    }
    output.join("\r\n")
}

fn strip_manifest_attribute(section: &str, attribute: &str) -> String {
    let mut output = Vec::new();
    let mut dropping_attribute = false;
    let prefix = format!("{attribute}:");
    for line in section.lines() {
        if line.starts_with(' ') {
            if !dropping_attribute {
                output.push(line);
            }
            continue;
        }
        dropping_attribute = line.starts_with(&prefix);
        if !dropping_attribute {
            output.push(line);
        }
    }
    output.join("\r\n")
}
