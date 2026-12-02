use eyre::Result;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Stage {
    Sync,
    Check,
    Compile,
    Jar,
    Junit,
    Headless,
}

impl Stage {
    pub(super) fn parse(text: &str) -> Result<Self> {
        match text.to_ascii_lowercase().as_str() {
            "sync" => Ok(Self::Sync),
            "check" => Ok(Self::Check),
            "compile" => Ok(Self::Compile),
            "jar" => Ok(Self::Jar),
            "junit" => Ok(Self::Junit),
            "headless" => Ok(Self::Headless),
            _ => {
                eyre::bail!(
                    "unknown stage {text:?}; use sync, check, compile, jar, junit, headless"
                );
            }
        }
    }
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Sync => "sync",
            Self::Check => "check",
            Self::Compile => "compile",
            Self::Jar => "jar",
            Self::Junit => "junit",
            Self::Headless => "headless",
        }
    }
}
