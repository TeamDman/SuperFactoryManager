/// Resolver-specific kind of one canonical content path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SfmPathKind {
    /// Native filesystem subject.
    File,
    /// Minecraft/SFM registry subject.
    Registry,
    /// Live or pinned named selection subject.
    Selection,
    /// Subject supplied by another registered resolver scheme.
    Contributed,
}
