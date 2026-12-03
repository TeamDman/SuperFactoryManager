#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncMode {
    /// Report changes without writing. Conflicts are still errors.
    DryRun,
    /// Require the destination to be byte-for-byte current, without writing.
    Check,
    /// Stage the complete change and apply it after a second preflight.
    Apply,
    /// Accept a contributor edit only after authored inputs render to those
    /// exact output bytes; never write or delete a generated source file.
    Reconcile,
}
