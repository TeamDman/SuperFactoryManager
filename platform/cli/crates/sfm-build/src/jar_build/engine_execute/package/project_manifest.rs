use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::project_manifest_implementation_title;
use chrono::Local;

pub(in crate::jar_build::engine) fn build_project_manifest(
    context: &ExecutionContext<'_>,
) -> eyre::Result<String> {
    let properties = &context.plan.properties;
    let mod_id = properties.get("mod_id").map_or("sfm", String::as_str);
    let mod_authors = properties.get("mod_authors").map_or("", String::as_str);
    let project_name = project_manifest_implementation_title(context)?;
    let mod_version = properties.get("mod_version").map_or("", String::as_str);
    let timestamp = Local::now().format("%Y-%m-%dT%H:%M:%S%z").to_string();
    let mut manifest = String::new();
    let attributes = [
        ("Manifest-Version", "1.0"),
        ("Specification-Title", mod_id),
        ("Specification-Vendor", mod_authors),
        ("Specification-Version", "1"),
        ("Implementation-Title", project_name.as_str()),
        ("Implementation-Version", mod_version),
        ("Implementation-Vendor", mod_authors),
        ("Implementation-Timestamp", timestamp.as_str()),
    ];
    for (key, value) in attributes {
        append_manifest_attribute(&mut manifest, key, value);
    }
    if context.plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev {
        append_manifest_attribute(&mut manifest, "MixinConfigs", "sfm.mixins.json");
    }
    manifest.push_str("\r\n");
    Ok(manifest)
}

fn append_manifest_attribute(manifest: &mut String, key: &str, value: &str) {
    manifest.push_str(key);
    manifest.push_str(": ");
    manifest.push_str(value);
    manifest.push_str("\r\n");
}
