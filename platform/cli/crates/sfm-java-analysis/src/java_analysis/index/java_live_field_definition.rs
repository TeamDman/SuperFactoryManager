use crate::java_analysis::JavaSymbolDefinitionOutput;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct JavaLiveFieldDefinition {
    pub(crate) definition: JavaSymbolDefinitionOutput,
    pub(crate) value_type: Option<String>,
}
