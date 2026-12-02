use facet::Facet;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Facet)]
pub(super) struct Receipt {
    pub(super) schema: String,
    pub(super) projection: String,
    pub(super) stage: String,
    pub(super) identity: String,
    pub(super) status: String,
    pub(super) reason: String,
    pub(super) inputs: BTreeMap<String, String>,
    pub(super) started_utc: String,
    pub(super) ended_utc: String,
    pub(super) exit_code: Option<i32>,
    pub(super) log: String,
    pub(super) artifact_path: Option<String>,
}
