use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(crate) enum ArtifactAuditSeverity {
    Error,
    Warning,
}
