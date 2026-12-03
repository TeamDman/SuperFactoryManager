use facet::Facet;

/// The root presentation policy for a live explorer.
#[derive(Clone, Copy, Debug, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ExplorerRootHoistMode {
    Auto,
    ShowRoots,
}

impl ExplorerRootHoistMode {
    pub(super) const fn canonical(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ShowRoots => "show-roots",
        }
    }
}
