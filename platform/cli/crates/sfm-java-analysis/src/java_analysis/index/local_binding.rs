use crate::java_analysis::JavaSymbolDefinitionOutput;

#[derive(Clone, Debug)]
pub(super) struct LocalBinding {
    pub(super) value_type: Option<String>,
    pub(super) definition: JavaSymbolDefinitionOutput,
}
