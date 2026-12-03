use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use sfm_core::hash::ContentHash;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct NodeOutputState {
    #[facet(proxy = JsonPath)]
    pub(crate) path: PathBuf,
    pub(crate) exists: bool,
    #[facet(rename = "sha1")]
    pub(crate) content_hash: Option<ContentHash>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_core::hash::ContentHashAlgorithm;

    #[test]
    fn node_output_state_roundtrips_legacy_sha1_key() {
        let hash = ContentHash::from_bytes(b"output", ContentHashAlgorithm::Blake3);
        let json = format!(r#"{{"path":"output.jar","exists":true,"sha1":"{hash}"}}"#);
        let output: NodeOutputState = facet_json::from_str(&json).unwrap();

        assert_eq!(output.content_hash, Some(hash));
        assert_eq!(facet_json::to_string(&output).unwrap(), json);
    }
}
