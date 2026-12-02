#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::jar_build::engine) enum BuildTarget {
    /// Compile selected source sets; no launch or jar packaging.
    Compile,
    Jar,
    Run,
    SourceOutputs,
}
