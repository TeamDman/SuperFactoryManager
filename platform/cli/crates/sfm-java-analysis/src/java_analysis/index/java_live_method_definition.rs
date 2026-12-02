use crate::java_analysis::JavaSymbolDefinitionOutput;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct JavaLiveMethodDefinition {
    pub(crate) definition: JavaSymbolDefinitionOutput,
    pub(crate) parameter_types: Vec<String>,
    pub(crate) return_type: Option<String>,
}
