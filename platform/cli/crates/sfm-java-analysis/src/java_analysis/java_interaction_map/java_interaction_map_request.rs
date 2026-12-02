use super::JavaInteractionMapWindowInput;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionTextPositionInput;
use crate::java_analysis::DefinitionWorkspaceIdentityInput;
use eyre::Result;
use eyre::bail;
use facet::Facet;

pub const JAVA_INTERACTION_MAP_REQUEST_SCHEMA: &str = "sfm.java-interaction-map-request/1";

/// Immutable per-document semantic-map request. A caller may page regions and
/// workspace inventory independently while retaining one document/workspace
/// generation. `known_semantic_fingerprint` permits a zero-payload refresh.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct JavaInteractionMapRequest {
    pub schema: String,
    pub request_id: u64,
    pub request_generation: u64,
    pub workspace: DefinitionWorkspaceIdentityInput,
    pub document: DefinitionDocumentInput,
    #[facet(default)]
    pub window: JavaInteractionMapWindowInput,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub known_semantic_fingerprint: Option<String>,
}

impl JavaInteractionMapRequest {
    #[must_use]
    pub fn new(
        request_id: u64,
        request_generation: u64,
        workspace: DefinitionWorkspaceIdentityInput,
        document: DefinitionDocumentInput,
    ) -> Self {
        Self {
            schema: JAVA_INTERACTION_MAP_REQUEST_SCHEMA.to_owned(),
            request_id,
            request_generation,
            workspace,
            document,
            window: JavaInteractionMapWindowInput::default(),
            known_semantic_fingerprint: None,
        }
    }

    #[must_use]
    pub fn with_window(mut self, window: JavaInteractionMapWindowInput) -> Self {
        self.window = window;
        self
    }

    #[must_use]
    pub fn with_known_semantic_fingerprint(mut self, fingerprint: impl Into<String>) -> Self {
        self.known_semantic_fingerprint = Some(fingerprint.into());
        self
    }

    /// Validate the complete portable request without consulting mutable state.
    ///
    /// # Errors
    ///
    /// Returns an error for a schema mismatch, invalid identity/hash, or an
    /// unbounded page request.
    pub fn validate(&self) -> Result<()> {
        if self.schema != JAVA_INTERACTION_MAP_REQUEST_SCHEMA {
            bail!("Java interaction-map request schema is unsupported");
        }
        if self.request_id == 0 {
            bail!("Java interaction-map request id must be positive");
        }
        self.workspace.validate()?;
        self.document.validate(&self.workspace)?;
        self.window.validate()?;
        if let Some(fingerprint) = &self.known_semantic_fingerprint {
            validate_blake3_fingerprint(fingerprint)?;
        }
        Ok(())
    }

    /// Reuse the established workspace/document validation and warm engine
    /// path without inventing a second source-authority contract.
    pub(crate) fn as_definition_request(&self) -> Result<DefinitionAtPositionRequest> {
        let position = DefinitionTextPositionInput::from_line_column(&self.document.text, 1, 1)?;
        Ok(DefinitionAtPositionRequest::new(
            self.request_id,
            self.request_generation,
            self.workspace.clone(),
            self.document.clone(),
            position,
        ))
    }
}

fn validate_blake3_fingerprint(value: &str) -> Result<()> {
    let Some(hex) = value.strip_prefix("blake3:") else {
        bail!("semantic fingerprint must use the blake3 algorithm");
    };
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("semantic fingerprint must contain exactly 64 hexadecimal digits");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::JAVA_INTERACTION_MAP_MAX_REGIONS;
    use super::super::test_fixtures::fixture;

    #[test]
    fn request_is_bounded_and_generation_tagged() {
        let (_directory, _workspace, request) = fixture();
        request.validate().expect("valid request");
        let mut invalid = request.clone();
        invalid.window.max_regions = JAVA_INTERACTION_MAP_MAX_REGIONS + 1;
        assert!(invalid.validate().is_err());
        invalid = request.with_known_semantic_fingerprint(format!("blake3:{}", "a".repeat(64)));
        invalid.validate().expect("valid known fingerprint");
    }
}
