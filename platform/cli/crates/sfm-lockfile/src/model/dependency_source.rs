use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum DependencySource {
    CurseMaven,
    Maven,
}
