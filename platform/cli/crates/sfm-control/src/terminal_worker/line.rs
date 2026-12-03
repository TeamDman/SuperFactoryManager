pub(super) enum Line {
    Eof,
    Bytes(Vec<u8>),
    TooLong,
}
