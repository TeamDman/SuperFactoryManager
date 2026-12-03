use crate::source_projection::PreparedSource;
use crate::source_projection::directive_scanner::ProjectFileDirective;
use crate::source_projection::directive_scanner::scan_with_header;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::RwLock;

pub(in crate::source_projection) struct SnapshotInput {
    pub(in crate::source_projection) bytes: Vec<u8>,
    pub(super) identity: OnceLock<String>,
    prepared: OnceLock<Result<Arc<PreparedSource>, String>>,
    pub(super) plain_java_output: OnceLock<Option<Vec<u8>>>,
    pub(super) static_text_output: OnceLock<Option<Vec<u8>>>,
    pub(super) rendered_variants: RwLock<HashMap<Vec<u8>, Arc<[u8]>>>,
    pub(super) header: Vec<ProjectFileDirective>,
}

impl SnapshotInput {
    pub(in crate::source_projection) fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            identity: OnceLock::new(),
            prepared: OnceLock::new(),
            plain_java_output: OnceLock::new(),
            static_text_output: OnceLock::new(),
            rendered_variants: RwLock::new(HashMap::new()),
            header: Vec::new(),
        }
    }

    pub(in crate::source_projection) fn identity(&self) -> &str {
        self.identity.get_or_init(|| sha256(&self.bytes))
    }

    pub(in crate::source_projection) fn prepare(
        &self,
        source: &str,
    ) -> Result<Arc<PreparedSource>> {
        self.prepared
            .get_or_init(|| {
                scan_with_header(source, &self.header)
                    .map(PreparedSource::from_scan)
                    .map(Arc::new)
                    .map_err(|e| format!("{e:#}"))
            })
            .as_ref()
            .map(Arc::clone)
            .map_err(|e| eyre::eyre!("{e}"))
    }
}
