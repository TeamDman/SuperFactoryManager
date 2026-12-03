use facet::Facet;

#[derive(Facet, Clone, Debug)]
pub(super) struct WorkerSourceFile {
    pub(super) path: String,
    pub(super) report_path: String,
    pub(super) source_set: String,
}
