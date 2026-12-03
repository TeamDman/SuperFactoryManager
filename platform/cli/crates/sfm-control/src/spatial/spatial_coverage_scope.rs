use facet::Facet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SpatialCoverageScope {
    Document,
    Workspace,
}

impl SpatialCoverageScope {
    #[must_use]
    pub const fn action_token(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Workspace => "workspace",
        }
    }
}
