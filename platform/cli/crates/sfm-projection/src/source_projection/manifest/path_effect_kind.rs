use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum PathEffectKind {
    /// An existing canonical file contains a whole-line conditional directive.
    Template,
    /// Copy a conditional file that is absent when this feature is disabled.
    Include,
    /// Select a separate implementation for an existing output path.
    Replace,
    /// Omit an otherwise-present output path.
    Exclude,
}

impl PathEffectKind {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Include => "include",
            Self::Replace => "replace",
            Self::Exclude => "exclude",
        }
    }
}
