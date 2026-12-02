use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewViewport {
    pub(crate) width: u16,
    pub(crate) height: u16,
}
