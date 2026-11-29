use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ArtifactSource {
    RemoteMaven,
    RemoteHttp,
    ExplicitSource,
    SourceBuild,
    LocalM2Cache,
    LocalGradleModuleCache,
    ExistingSfmCacheUnknown,
}

impl ArtifactSource {
    #[must_use]
    pub fn is_fresh_slate_portable(&self) -> bool {
        matches!(
            self,
            Self::RemoteMaven | Self::RemoteHttp | Self::SourceBuild
        )
    }

    #[must_use]
    pub fn is_local_cache(&self) -> bool {
        matches!(self, Self::LocalM2Cache | Self::LocalGradleModuleCache)
    }

    #[must_use]
    pub fn can_be_materialized_from_source(&self) -> bool {
        matches!(self, Self::ExplicitSource | Self::SourceBuild)
    }

    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::RemoteMaven => "remote-maven",
            Self::RemoteHttp => "remote-http",
            Self::ExplicitSource => "explicit-artifact-source",
            Self::SourceBuild => "source-build",
            Self::LocalM2Cache => "local-m2-cache",
            Self::LocalGradleModuleCache => "local-gradle-module-cache",
            Self::ExistingSfmCacheUnknown => "existing-sfm-cache-unknown",
        }
    }
}
