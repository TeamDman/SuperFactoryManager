#[derive(Clone, Debug)]
pub(crate) struct LatestFrame {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bgra: Vec<u8>,
}
