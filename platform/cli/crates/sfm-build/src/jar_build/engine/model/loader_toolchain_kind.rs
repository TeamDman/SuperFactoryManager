use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum LoaderToolchainKind {
    ForgeGradleForge,
    ForgeGradleNeoForgeGroup,
    NeoGradleUserdev,
}
