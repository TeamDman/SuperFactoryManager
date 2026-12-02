use super::DefinitionAtPositionEngineTelemetry;
use crate::java_analysis::JavaInteractionMapResult;

pub struct JavaInteractionMapEngineOutput {
    pub result: JavaInteractionMapResult,
    pub telemetry: DefinitionAtPositionEngineTelemetry,
}
