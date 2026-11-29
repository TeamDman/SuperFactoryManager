use facet::Facet;
use std::path::Path;

/// A store of derived Minecraft dependencies in an SFM toolchain cache.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DependencyCacheKind {
    /// Joined Minecraft sources and mappings prepared by MCP.
    Mcp,
    /// Forge development classes, sources and mappings.
    Forge,
    /// Mod dependencies remapped for a development classpath.
    Remap,
    /// Compiled Minecraft classes and sources prepared by `NeoForm`.
    Neoform,
}

impl DependencyCacheKind {
    pub const ALL: [Self; 4] = [Self::Mcp, Self::Forge, Self::Remap, Self::Neoform];

    #[must_use]
    pub fn store(self) -> &'static Path {
        Path::new(match self {
            Self::Mcp if cfg!(target_os = "linux") => "forge-linux-v1/mcp",
            Self::Forge if cfg!(target_os = "linux") => "forge-linux-v1/forge",
            Self::Remap if cfg!(target_os = "linux") => "forge-linux-v1/remap",
            Self::Mcp => "forge-preparation-v1/mcp",
            Self::Forge => "forge-preparation-v1/forge",
            Self::Remap => "dependency-remap-v1",
            Self::Neoform if cfg!(target_os = "linux") => "local-dependencies-linux-v1",
            Self::Neoform => "local-dependencies-v1",
        })
    }
}
