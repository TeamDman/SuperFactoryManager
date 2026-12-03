#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SyncReport {
    pub created: Vec<String>,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
    pub unchanged: Vec<String>,
    pub manifest_changed: bool,
}

impl SyncReport {
    #[must_use]
    pub fn needs_write(&self) -> bool {
        self.manifest_changed
            || !self.created.is_empty()
            || !self.updated.is_empty()
            || !self.removed.is_empty()
    }
}
