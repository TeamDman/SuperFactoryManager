use super::review_paths::resolve_path;
use super::review_paths::review_repository_root;
use sfm_core::cancellation::CancellationToken;
use sfm_release_review::release_review_capture::CaptureBudget;
use sfm_release_review::release_review_ledger::parse;
use sfm_release_review::release_review_ledger_resolve::Resolution;
use sfm_release_review::release_review_ledger_resolve::resolve;
use std::collections::BTreeMap;
use std::fs::canonicalize;
use std::path::Path;
use std::time::Duration;

pub(super) fn resolve_ledger_at(path: &Path, input: &str) -> eyre::Result<Resolution> {
    let ledger = parse(input)?;
    let parent = canonicalize(
        path.parent()
            .ok_or_else(|| eyre::eyre!("review path has no parent"))?,
    )?;
    let path = parent.join(
        path.file_name()
            .ok_or_else(|| eyre::eyre!("review path has no filename"))?,
    );
    let cancellation = CancellationToken::new();
    let budget = CaptureBudget::with_timeout(&cancellation, Duration::from_secs(10));
    let mut roots = BTreeMap::new();
    for target in &ledger.targets {
        let hint = resolve_path(&parent, Path::new(&target.root_hint));
        budget.check()?;
        let root = review_repository_root(&hint)?;
        budget.check()?;
        roots.insert(target.id.clone(), root);
    }
    resolve(&ledger, &path, &roots, &cancellation)
}
