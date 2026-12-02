use super::JavaDefinitionResolutionSurface;
use crate::java_analysis::syntax::JavaSyntaxFile;
use std::sync::Arc;

pub(super) struct JavaIndexModel {
    pub(super) files: Vec<JavaSyntaxFile>,
    pub(super) resolution: Arc<JavaDefinitionResolutionSurface>,
}
