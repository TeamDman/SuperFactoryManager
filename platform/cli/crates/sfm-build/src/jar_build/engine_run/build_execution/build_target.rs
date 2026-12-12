#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::jar_build::engine) enum BuildTarget {
    /// Compile selected source sets; no launch or jar packaging.
    Compile,
    Jar,
    Run,
    /// Compile main sources and resources for `JUnit` tests, skipping gametest and datagen.
    UnitTest,
    SourceOutputs,
}
