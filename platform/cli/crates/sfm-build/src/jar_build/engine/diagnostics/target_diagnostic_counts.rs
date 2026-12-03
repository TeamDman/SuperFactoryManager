#[derive(Clone, Copy, Debug, Default)]
pub(in crate::jar_build::engine) struct TargetDiagnosticCounts {
    pub(in crate::jar_build::engine) warnings: usize,
    pub(in crate::jar_build::engine) errors: usize,
}

impl TargetDiagnosticCounts {
    pub(in crate::jar_build::engine) fn add(&mut self, other: Self) {
        self.warnings += other.warnings;
        self.errors += other.errors;
    }
}
