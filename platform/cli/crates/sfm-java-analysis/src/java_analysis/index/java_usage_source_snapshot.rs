use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaSourceFile;

#[derive(Clone, Copy)]
pub(crate) struct JavaUsageSourceSnapshot<'snapshot> {
    pub(crate) files: &'snapshot [JavaSourceFile],
    pub(crate) sources: &'snapshot [String],
    pub(crate) dependencies: Option<&'snapshot DependencyJavaSymbolIndexBody>,
}
