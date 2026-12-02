use crate::review_session_v1::DocumentRevisionV1;
use crate::review_session_v2::ReviewSessionV2;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;

pub(super) fn embedded_documents(
    session: &ReviewSessionV2,
) -> Result<BTreeMap<&str, &DocumentRevisionV1>> {
    let mut answer = BTreeMap::new();
    for lane in &session.revision_lanes {
        for document in lane.before.documents.iter().chain(&lane.after.documents) {
            if let Some(previous) = answer.insert(document.id.as_str(), document)
                && previous != document
            {
                return Err(eyre!(
                    "duplicate embedded document revision '{}'",
                    document.id
                ));
            }
        }
    }
    Ok(answer)
}
