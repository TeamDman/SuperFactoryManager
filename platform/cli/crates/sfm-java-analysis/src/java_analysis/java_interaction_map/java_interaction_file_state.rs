use facet::Facet;

#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum JavaInteractionFileState {
    Covered,
    Partial,
    UnsupportedExtension,
    Missing,
    Stale,
    ParseFailed,
    LayoutFailed,
    IndexFailed,
    Timeout,
    Skipped,
    Failed,
}
