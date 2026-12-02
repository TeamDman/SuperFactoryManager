use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum MigrationDecisionV1 {
    Unresolved,
    Retargeted,
    RelocationConfirmed,
    SelectorEdited,
    Archived,
    Discarded,
    Deferred,
}
