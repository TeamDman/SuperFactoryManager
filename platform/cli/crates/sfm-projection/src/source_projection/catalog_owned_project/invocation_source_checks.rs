/// Private admission policy retained only by one development CLI invocation.
#[derive(Clone, Copy, Debug)]
pub(super) enum InvocationSourceChecks {
    VerifiedOnce,
    Skipped,
}
