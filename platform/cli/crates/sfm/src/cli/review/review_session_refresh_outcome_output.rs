use facet::Facet;

#[derive(Clone, Copy, Debug, Facet)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum ReviewSessionRefreshOutcomeOutput {
    Refreshed,
    Refused,
}
