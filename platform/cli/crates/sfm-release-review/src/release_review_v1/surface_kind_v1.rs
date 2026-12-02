use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum SurfaceKindV1 {
    Declaration,
    Signature,
    Body,
    Field,
    Import,
    DiffHunk,
    File,
    Binary,
    Unsupported,
}
