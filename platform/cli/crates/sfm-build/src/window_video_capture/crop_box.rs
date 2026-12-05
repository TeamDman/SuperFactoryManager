/// A half-open pixel region in a captured texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropBox {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl CropBox {
    #[must_use]
    pub fn width(self) -> u32 {
        self.right - self.left
    }

    #[must_use]
    pub fn height(self) -> u32 {
        self.bottom - self.top
    }
}
