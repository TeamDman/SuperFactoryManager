use super::stage::Stage;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub(super) struct Row {
    pub(super) projection: String,
    pub(super) stage: String,
    pub(super) status: String,
    pub(super) reason: String,
    pub(super) receipt: Option<String>,
    pub(super) identity: Option<String>,
}

impl Row {
    pub(super) fn is_success(&self) -> bool {
        self.status == "passed" || self.status == "reused"
    }

    pub(super) fn count_status(rows: &[Row], status: &str) -> usize {
        rows.iter().filter(|row| row.status == status).count()
    }

    pub(super) fn skipped(key: &str, stage: Stage, reason: &str) -> Self {
        Self::new(key, stage, "skipped", reason, None, None)
    }

    pub(super) fn new(
        key: &str,
        stage: Stage,
        status: &str,
        reason: &str,
        receipt: Option<String>,
        identity: Option<String>,
    ) -> Self {
        Self {
            projection: key.to_owned(),
            stage: stage.label().to_owned(),
            status: status.to_owned(),
            reason: reason.to_owned(),
            receipt,
            identity,
        }
    }
}
