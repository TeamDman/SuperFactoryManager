use facet::Facet;

/// Destination provider for catalog-native release publishing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Facet)]
#[repr(u8)]
#[facet(rename_all = "kebab-case")]
pub enum CatalogReleaseProvider {
    /// GitHub release with a single `<mod_version>` tag and all selected JAR assets.
    Github,
    /// Modrinth per-Minecraft-version release uploads.
    Modrinth,
    /// `CurseForge` per-Minecraft-version release uploads.
    Curseforge,
}

impl CatalogReleaseProvider {
    /// Default full release provider set in execution order.
    #[must_use]
    pub const fn all() -> [Self; 3] {
        [Self::Github, Self::Modrinth, Self::Curseforge]
    }
}
