use super::DefinitionAtPositionEngineTelemetry;
use crate::java_analysis::DefinitionAtPositionResult;

pub struct DefinitionAtPositionEngineOutput {
    pub result: DefinitionAtPositionResult,
    pub telemetry: DefinitionAtPositionEngineTelemetry,
}
