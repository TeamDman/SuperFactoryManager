use super::super::DefinitionAtPositionResult;
use super::super::JavaInteractionMapResult;
use super::super::UsageAtPositionResult;
use super::schema::SYMBOL_SERVER_CANCEL_SCHEMA;
use super::schema::SYMBOL_SERVER_DEFINITION_SCHEMA;
use super::schema::SYMBOL_SERVER_ERROR_SCHEMA;
use super::schema::SYMBOL_SERVER_HELLO_SCHEMA;
use super::schema::SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA;
use super::schema::SYMBOL_SERVER_PING_SCHEMA;
use super::schema::SYMBOL_SERVER_SHUTDOWN_SCHEMA;
use super::schema::SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA;
use super::schema::SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA;
use super::symbol_server_cancellation_output::SymbolServerCancellationOutput;
use super::symbol_server_definition_cancelled_output::SymbolServerDefinitionCancelledOutput;
use super::symbol_server_definition_error_output::SymbolServerDefinitionErrorOutput;
use super::symbol_server_error_output::SymbolServerErrorOutput;
use super::symbol_server_hello_output::SymbolServerHelloOutput;
use super::symbol_server_java_interaction_map_cancelled_output::SymbolServerJavaInteractionMapCancelledOutput;
use super::symbol_server_java_interaction_map_error_output::SymbolServerJavaInteractionMapErrorOutput;
use super::symbol_server_protocol_error::SymbolServerProtocolError;
use super::symbol_server_usage_at_position_cancelled_output::SymbolServerUsageAtPositionCancelledOutput;
use super::symbol_server_usage_at_position_error_output::SymbolServerUsageAtPositionErrorOutput;
use super::symbol_server_workspace_generation_output::SymbolServerWorkspaceGenerationOutput;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
#[facet(tag = "kind", rename_all = "kebab-case")]
#[repr(C)]
pub enum SymbolServerFrame {
    Hello {
        schema: String,
        hello: SymbolServerHelloOutput,
    },
    DefinitionResult {
        schema: String,
        result: Box<DefinitionAtPositionResult>,
    },
    DefinitionCancelled {
        schema: String,
        cancellation: SymbolServerDefinitionCancelledOutput,
    },
    DefinitionFailed {
        schema: String,
        error: SymbolServerDefinitionErrorOutput,
    },
    UsageAtPositionResult {
        schema: String,
        result: Box<UsageAtPositionResult>,
    },
    UsageAtPositionCancelled {
        schema: String,
        cancellation: SymbolServerUsageAtPositionCancelledOutput,
    },
    UsageAtPositionFailed {
        schema: String,
        error: SymbolServerUsageAtPositionErrorOutput,
    },
    JavaInteractionMapResult {
        schema: String,
        result: Box<JavaInteractionMapResult>,
    },
    JavaInteractionMapCancelled {
        schema: String,
        cancellation: SymbolServerJavaInteractionMapCancelledOutput,
    },
    JavaInteractionMapFailed {
        schema: String,
        error: SymbolServerJavaInteractionMapErrorOutput,
    },
    Cancelled {
        schema: String,
        cancellation: SymbolServerCancellationOutput,
    },
    WorkspaceGeneration {
        schema: String,
        update: SymbolServerWorkspaceGenerationOutput,
    },
    Pong {
        schema: String,
        nonce: u64,
    },
    Shutdown {
        schema: String,
    },
    Error {
        schema: String,
        error: SymbolServerErrorOutput,
    },
}

impl SymbolServerFrame {
    #[must_use]
    pub fn schema(&self) -> &str {
        match self {
            Self::Hello { schema, .. }
            | Self::DefinitionResult { schema, .. }
            | Self::DefinitionCancelled { schema, .. }
            | Self::DefinitionFailed { schema, .. }
            | Self::UsageAtPositionResult { schema, .. }
            | Self::UsageAtPositionCancelled { schema, .. }
            | Self::UsageAtPositionFailed { schema, .. }
            | Self::JavaInteractionMapResult { schema, .. }
            | Self::JavaInteractionMapCancelled { schema, .. }
            | Self::JavaInteractionMapFailed { schema, .. }
            | Self::Cancelled { schema, .. }
            | Self::WorkspaceGeneration { schema, .. }
            | Self::Pong { schema, .. }
            | Self::Shutdown { schema }
            | Self::Error { schema, .. } => schema,
        }
    }

    #[must_use]
    pub const fn expected_schema(&self) -> &'static str {
        match self {
            Self::Hello { .. } => SYMBOL_SERVER_HELLO_SCHEMA,
            Self::DefinitionResult { .. }
            | Self::DefinitionCancelled { .. }
            | Self::DefinitionFailed { .. } => SYMBOL_SERVER_DEFINITION_SCHEMA,
            Self::UsageAtPositionResult { .. }
            | Self::UsageAtPositionCancelled { .. }
            | Self::UsageAtPositionFailed { .. } => SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA,
            Self::JavaInteractionMapResult { .. }
            | Self::JavaInteractionMapCancelled { .. }
            | Self::JavaInteractionMapFailed { .. } => SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA,
            Self::Cancelled { .. } => SYMBOL_SERVER_CANCEL_SCHEMA,
            Self::WorkspaceGeneration { .. } => SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA,
            Self::Pong { .. } => SYMBOL_SERVER_PING_SCHEMA,
            Self::Shutdown { .. } => SYMBOL_SERVER_SHUTDOWN_SCHEMA,
            Self::Error { .. } => SYMBOL_SERVER_ERROR_SCHEMA,
        }
    }

    /// Validate the independently versioned schema for this frame kind.
    ///
    /// # Errors
    ///
    /// Returns an error when the frame schema does not match its kind.
    pub fn validate_schema(&self) -> Result<(), SymbolServerProtocolError> {
        if self.schema() == self.expected_schema() {
            Ok(())
        } else {
            Err(SymbolServerProtocolError::SchemaMismatch {
                expected: self.expected_schema(),
                actual: self.schema().to_owned(),
            })
        }
    }
}
