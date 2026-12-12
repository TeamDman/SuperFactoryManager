/// One uncompressed file entry stored in a [`crate::JarArchive`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JarEntry {
    pub name: String,
    pub bytes: Vec<u8>,
}
