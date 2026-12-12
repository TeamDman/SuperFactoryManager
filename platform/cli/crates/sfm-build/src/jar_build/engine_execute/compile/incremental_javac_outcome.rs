/// Result of attempting a classfile-ABI incremental `javac` run for a source set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum IncrementalJavacOutcome {
    /// Upstream bytecode changed without affecting any compile-time ABI referenced here.
    NoOpAbiUnchanged,
    /// Incrementally compiled a strict subset of sources across one or more ABI rounds.
    Compiled {
        compiled_files: usize,
        rounds: usize,
    },
    /// Incremental compile is inapplicable; caller should run a full clean compile.
    NeedsCleanBuild(&'static str),
}
