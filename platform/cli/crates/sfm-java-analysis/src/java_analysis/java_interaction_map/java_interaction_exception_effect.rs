use facet::Facet;

#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum JavaInteractionExceptionEffect {
    ApprovedException,
    FailsStrictProfile,
    Informational,
}
