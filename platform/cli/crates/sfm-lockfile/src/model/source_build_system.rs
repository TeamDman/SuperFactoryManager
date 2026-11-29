use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SourceBuildSystem {
    GradleWrapper,
    CargoCommand,
}
