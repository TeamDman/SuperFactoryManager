use sfm_projection::sync::SyncMode;

#[derive(Clone, Copy)]
pub(super) enum GenerationPolicy {
    Requested(SyncMode),
    CheckSnapshot,
    BuildRun,
}
