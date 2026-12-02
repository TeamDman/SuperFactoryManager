use super::DefinitionAtPositionEngineTelemetry;
use crate::java_analysis::UsageAtPositionResult;

pub struct UsageAtPositionEngineOutput {
    pub result: UsageAtPositionResult,
    pub telemetry: DefinitionAtPositionEngineTelemetry,
}
