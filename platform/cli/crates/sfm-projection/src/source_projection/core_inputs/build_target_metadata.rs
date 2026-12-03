use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct BuildTargetMetadata {
    pub java_major: u16,
    pub loader: String,
}

#[must_use]
pub fn expected_build_target(target: &str) -> (&'static str, u16) {
    let loader = if matches!(target, "1.19.2" | "1.19.4" | "1.20") {
        "forge"
    } else {
        "neoforge"
    };
    let java = match target {
        "26.1.2" => 25,
        "1.21.0" | "1.21.1" => 21,
        _ => 17,
    };
    (loader, java)
}

pub(super) fn supported_target(target: &str) -> bool {
    SUPPORTED_TARGETS.iter().any(|(id, _)| *id == target)
}
