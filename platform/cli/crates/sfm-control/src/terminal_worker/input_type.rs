use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub(super) enum InputType {
    Touch,
    Quit,
}
