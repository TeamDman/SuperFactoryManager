use facet::Facet;

#[derive(Clone, Copy, Debug, Default, Eq, Facet, PartialEq)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum BaselineKind {
    #[default]
    ReleaseTag,
    DevelopmentHead,
}
