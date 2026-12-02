use super::JavaInteractionClassificationOutput;
use super::JavaInteractionDomainOutput;
use super::JavaInteractionExceptionOutput;
use super::JavaInteractionFileOutput;
use super::JavaInteractionMapOutcome;
use super::JavaInteractionMapPageOutput;
use super::JavaInteractionMapRequest;
use super::JavaInteractionOutlinkOutput;
use super::JavaInteractionProjectionOutput;
use super::JavaInteractionReciprocityOutput;
use super::JavaInteractionRegionOutput;
use crate::java_analysis::DefinitionDocumentIdentityOutput;
use crate::java_analysis::DiagnosticSeverity;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use facet::Facet;

pub const JAVA_INTERACTION_MAP_SCHEMA: &str = "sfm.java-interaction-map/1";

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct JavaInteractionMapResult {
    pub schema: String,
    pub request_id: u64,
    pub request_generation: u64,
    pub workspace_generation: u64,
    pub workspace_fingerprint: String,
    pub document_generation: u64,
    pub semantic_generation: u64,
    pub semantic_fingerprint: String,
    pub outcome: JavaInteractionMapOutcome,
    pub document: DefinitionDocumentIdentityOutput,
    pub domains: Vec<JavaInteractionDomainOutput>,
    pub projections: Vec<JavaInteractionProjectionOutput>,
    pub regions: Vec<JavaInteractionRegionOutput>,
    pub classifications: Vec<JavaInteractionClassificationOutput>,
    pub outlinks: Vec<JavaInteractionOutlinkOutput>,
    pub reciprocity: Vec<JavaInteractionReciprocityOutput>,
    pub exceptions: Vec<JavaInteractionExceptionOutput>,
    pub files: Vec<JavaInteractionFileOutput>,
    pub page: JavaInteractionMapPageOutput,
    pub diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
}

impl JavaInteractionMapResult {
    #[must_use]
    pub fn not_modified(
        request: &JavaInteractionMapRequest,
        semantic_generation: u64,
        semantic_fingerprint: String,
    ) -> Self {
        Self {
            schema: JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
            request_id: request.request_id,
            request_generation: request.request_generation,
            workspace_generation: request.workspace.workspace_generation,
            workspace_fingerprint: request.workspace.workspace_fingerprint.clone(),
            document_generation: request.request_generation,
            semantic_generation,
            semantic_fingerprint,
            outcome: JavaInteractionMapOutcome::NotModified,
            document: DefinitionDocumentIdentityOutput::from(&request.document),
            domains: Vec::new(),
            projections: Vec::new(),
            regions: Vec::new(),
            classifications: Vec::new(),
            outlinks: Vec::new(),
            reciprocity: Vec::new(),
            exceptions: Vec::new(),
            files: Vec::new(),
            page: JavaInteractionMapPageOutput {
                region_offset: request.window.region_offset,
                returned_regions: 0,
                total_regions: 0,
                next_region_offset: None,
                inventory_offset: request.window.inventory_offset,
                returned_inventory_files: 0,
                total_inventory_files: 0,
                next_inventory_offset: None,
                encoded_bytes: 0,
            },
            diagnostics: Vec::new(),
        }
    }

    #[must_use]
    pub fn invalid_request(
        request: &JavaInteractionMapRequest,
        message: impl Into<String>,
    ) -> Self {
        Self::terminal(
            request,
            JavaInteractionMapOutcome::InvalidRequest,
            "java.interaction-map-invalid-request",
            message,
        )
    }

    #[must_use]
    pub fn stale_document(request: &JavaInteractionMapRequest, message: impl Into<String>) -> Self {
        Self::terminal(
            request,
            JavaInteractionMapOutcome::StaleDocument,
            "java.interaction-map-stale-document",
            message,
        )
    }

    #[must_use]
    pub fn unavailable(request: &JavaInteractionMapRequest, message: impl Into<String>) -> Self {
        Self::terminal(
            request,
            JavaInteractionMapOutcome::Unavailable,
            "java.interaction-map-unavailable",
            message,
        )
    }

    fn terminal(
        request: &JavaInteractionMapRequest,
        outcome: JavaInteractionMapOutcome,
        diagnostic_code: &str,
        message: impl Into<String>,
    ) -> Self {
        let semantic_fingerprint = format!("blake3:{}", "0".repeat(64));
        Self {
            schema: JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
            request_id: request.request_id,
            request_generation: request.request_generation,
            workspace_generation: request.workspace.workspace_generation,
            workspace_fingerprint: request.workspace.workspace_fingerprint.clone(),
            document_generation: request.request_generation,
            semantic_generation: 0,
            semantic_fingerprint,
            outcome,
            document: DefinitionDocumentIdentityOutput::from(&request.document),
            domains: Vec::new(),
            projections: Vec::new(),
            regions: Vec::new(),
            classifications: Vec::new(),
            outlinks: Vec::new(),
            reciprocity: Vec::new(),
            exceptions: Vec::new(),
            files: Vec::new(),
            page: JavaInteractionMapPageOutput {
                region_offset: request.window.region_offset,
                returned_regions: 0,
                total_regions: 0,
                next_region_offset: None,
                inventory_offset: request.window.inventory_offset,
                returned_inventory_files: 0,
                total_inventory_files: 0,
                next_inventory_offset: None,
                encoded_bytes: 0,
            },
            diagnostics: vec![JavaAnalysisDiagnosticOutput {
                code: diagnostic_code.to_owned(),
                severity: DiagnosticSeverity::Error,
                message: message.into(),
                span: None,
            }],
        }
    }
}
