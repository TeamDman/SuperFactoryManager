use crate::java_analysis::JAVA_INTERACTION_MAP_SCHEMA;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use crate::java_analysis::JavaInteractionMapRequest;
use blake3::Hasher;

pub(super) fn java_interaction_semantic_identity(
    request: &JavaInteractionMapRequest,
    surface: &JavaDefinitionResolutionSurface,
) -> (u64, String) {
    let mut hasher = Hasher::new();
    for value in [
        JAVA_INTERACTION_MAP_SCHEMA,
        request.workspace.workspace_fingerprint.as_str(),
        request.document.content_hash.as_str(),
        surface.context().parser_fingerprint.as_str(),
        surface.context().index_fingerprint.as_str(),
    ] {
        hasher.update(&u64::try_from(value.len()).unwrap_or(u64::MAX).to_le_bytes());
        hasher.update(value.as_bytes());
    }
    hasher.update(
        &u64::try_from(surface.files().len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    for file in surface.files() {
        for value in [
            file.report_path.as_str(),
            file.source_set.as_str(),
            file.source_hash.as_str(),
        ] {
            hasher.update(&u64::try_from(value.len()).unwrap_or(u64::MAX).to_le_bytes());
            hasher.update(value.as_bytes());
        }
    }
    let hash = hasher.finalize();
    let mut generation_bytes = [0_u8; 8];
    generation_bytes.copy_from_slice(&hash.as_bytes()[..8]);
    (
        java_wire_generation(generation_bytes),
        format!("blake3:{}", hash.to_hex()),
    )
}

/// Semantic generations cross the Rust/Java wire as non-negative Java longs.
/// The full BLAKE3 fingerprint remains the collision-resistant identity.
fn java_wire_generation(bytes: [u8; 8]) -> u64 {
    u64::from_le_bytes(bytes) & (i64::MAX as u64)
}

#[cfg(test)]
mod tests {
    use super::java_wire_generation;

    #[test]
    fn java_wire_generations_never_set_the_signed_long_bit() {
        assert_eq!(java_wire_generation([0; 8]), 0);
        assert_eq!(java_wire_generation([u8::MAX; 8]), i64::MAX as u64);
        i64::try_from(java_wire_generation([0, 0, 0, 0, 0, 0, 0, 0x80])).unwrap();
    }
}
