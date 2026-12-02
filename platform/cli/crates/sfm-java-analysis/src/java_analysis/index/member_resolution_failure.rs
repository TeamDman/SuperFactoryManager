use crate::java_analysis::JavaSymbolIdentityOutput;

#[derive(Clone, Debug)]
pub(super) enum MemberResolutionFailure {
    Unresolved,
    Ambiguous(Vec<JavaSymbolIdentityOutput>),
    Inaccessible,
}
