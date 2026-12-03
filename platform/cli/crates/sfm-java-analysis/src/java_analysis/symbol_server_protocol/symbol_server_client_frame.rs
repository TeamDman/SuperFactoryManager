use super::super::DefinitionAtPositionRequest;
use super::super::JavaInteractionMapRequest;
use super::super::UsageAtPositionRequest;
use super::schema::SYMBOL_SERVER_CANCEL_SCHEMA;
use super::schema::SYMBOL_SERVER_DEFINITION_SCHEMA;
use super::schema::SYMBOL_SERVER_HELLO_SCHEMA;
use super::schema::SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA;
use super::schema::SYMBOL_SERVER_PING_SCHEMA;
use super::schema::SYMBOL_SERVER_SHUTDOWN_SCHEMA;
use super::schema::SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA;
use super::schema::SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA;
use super::symbol_server_client_hello::SymbolServerClientHello;
use super::symbol_server_protocol_error::SymbolServerProtocolError;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
#[facet(tag = "kind", rename_all = "kebab-case")]
#[repr(C)]
pub enum SymbolServerClientFrame {
    Hello {
        schema: String,
        hello: SymbolServerClientHello,
    },
    Definition {
        schema: String,
        request: Box<DefinitionAtPositionRequest>,
    },
    UsageAtPosition {
        schema: String,
        request: Box<UsageAtPositionRequest>,
    },
    JavaInteractionMap {
        schema: String,
        request: Box<JavaInteractionMapRequest>,
    },
    Cancel {
        schema: String,
        request_id: u64,
        request_generation: u64,
        workspace_generation: u64,
        reason: String,
    },
    WorkspaceGeneration {
        schema: String,
        workspace_generation: u64,
    },
    Ping {
        schema: String,
        nonce: u64,
    },
    Shutdown {
        schema: String,
        reason: String,
    },
}

impl SymbolServerClientFrame {
    #[must_use]
    pub fn hello(hello: SymbolServerClientHello) -> Self {
        Self::Hello {
            schema: SYMBOL_SERVER_HELLO_SCHEMA.to_owned(),
            hello,
        }
    }

    #[must_use]
    pub fn definition(request: DefinitionAtPositionRequest) -> Self {
        Self::Definition {
            schema: SYMBOL_SERVER_DEFINITION_SCHEMA.to_owned(),
            request: Box::new(request),
        }
    }

    #[must_use]
    pub fn usage_at_position(request: UsageAtPositionRequest) -> Self {
        Self::UsageAtPosition {
            schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
            request: Box::new(request),
        }
    }

    #[must_use]
    pub fn java_interaction_map(request: JavaInteractionMapRequest) -> Self {
        Self::JavaInteractionMap {
            schema: SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
            request: Box::new(request),
        }
    }

    #[must_use]
    pub fn cancel(
        request_id: u64,
        request_generation: u64,
        workspace_generation: u64,
        reason: impl Into<String>,
    ) -> Self {
        Self::Cancel {
            schema: SYMBOL_SERVER_CANCEL_SCHEMA.to_owned(),
            request_id,
            request_generation,
            workspace_generation,
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn workspace_generation(workspace_generation: u64) -> Self {
        Self::WorkspaceGeneration {
            schema: SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA.to_owned(),
            workspace_generation,
        }
    }

    #[must_use]
    pub fn ping(nonce: u64) -> Self {
        Self::Ping {
            schema: SYMBOL_SERVER_PING_SCHEMA.to_owned(),
            nonce,
        }
    }

    #[must_use]
    pub fn shutdown(reason: impl Into<String>) -> Self {
        Self::Shutdown {
            schema: SYMBOL_SERVER_SHUTDOWN_SCHEMA.to_owned(),
            reason: reason.into(),
        }
    }

    #[must_use]
    pub fn schema(&self) -> &str {
        match self {
            Self::Hello { schema, .. }
            | Self::Definition { schema, .. }
            | Self::UsageAtPosition { schema, .. }
            | Self::JavaInteractionMap { schema, .. }
            | Self::Cancel { schema, .. }
            | Self::WorkspaceGeneration { schema, .. }
            | Self::Ping { schema, .. }
            | Self::Shutdown { schema, .. } => schema,
        }
    }

    #[must_use]
    pub const fn expected_schema(&self) -> &'static str {
        match self {
            Self::Hello { .. } => SYMBOL_SERVER_HELLO_SCHEMA,
            Self::Definition { .. } => SYMBOL_SERVER_DEFINITION_SCHEMA,
            Self::UsageAtPosition { .. } => SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA,
            Self::JavaInteractionMap { .. } => SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA,
            Self::Cancel { .. } => SYMBOL_SERVER_CANCEL_SCHEMA,
            Self::WorkspaceGeneration { .. } => SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA,
            Self::Ping { .. } => SYMBOL_SERVER_PING_SCHEMA,
            Self::Shutdown { .. } => SYMBOL_SERVER_SHUTDOWN_SCHEMA,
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
