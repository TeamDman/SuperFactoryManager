#[derive(Debug)]
pub(super) enum ClassConstant {
    Utf8(String),
    Class { name_index: u16 },
    Other,
}
