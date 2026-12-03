use crate::source_projection::context::ProjectionContext;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;

pub(super) fn target_id(context: &ProjectionContext) -> Result<&'static str> {
    SUPPORTED_TARGETS
        .iter()
        .find(|(_, minecraft)| *minecraft == context.minecraft_version)
        .map(|(id, _)| *id)
        .ok_or_else(|| {
            eyre::eyre!(
                "unsupported core Minecraft version `{}`",
                context.minecraft_version
            )
        })
}

pub(super) fn validate_target_flags(
    context: &ProjectionContext,
    target: &str,
    loader: &str,
) -> Result<()> {
    let mut expected = SUPPORTED_TARGETS
        .iter()
        .map(|(id, _)| (format!("mc_{}", id.replace('.', "_")), *id == target))
        .collect::<BTreeMap<_, _>>();
    expected.insert("forge".to_owned(), loader == "forge");
    expected.insert("neoforge".to_owned(), loader == "neoforge");
    ensure!(
        context.targets == expected,
        "core target booleans do not match the declared Minecraft version and loader"
    );
    Ok(())
}
