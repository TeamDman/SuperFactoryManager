#[derive(Clone, Debug)]
pub(super) enum ImplicitReceiverResolution {
    Resolved(String),
    KnownNonPolicy,
    Unresolved,
}
