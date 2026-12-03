use eyre::Context as _;
use sfm_release_review::release_review_git::open_review_repository;
use sfm_release_review::release_review_v1;
use std::fs::canonicalize;
use std::fs::create_dir_all;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn resolve_review_document_path(
    invocation_dir: &Path,
    requested_path: &Path,
) -> PathBuf {
    if requested_path.is_absolute() {
        requested_path.to_owned()
    } else {
        invocation_dir.join(requested_path)
    }
}

pub(super) fn resolve_bound_repository_root(
    invocation_dir: &Path,
    review_path: &Path,
    binding: &release_review_v1::RepositoryBindingV1,
) -> PathBuf {
    for evidence_path in &binding.review_evidence_paths {
        let evidence_path = Path::new(evidence_path);
        if review_path.ends_with(evidence_path) {
            let mut root = review_path.to_path_buf();
            for _ in evidence_path.components() {
                let _ = root.pop();
            }
            return root;
        }
    }
    let hinted = resolve_path(invocation_dir, Path::new(&binding.root_hint));
    // A copied/renamed review no longer ends in its original evidence path.
    // Its relative hint may resolve inside the repository (Java launches the
    // probe beside the review), but capture paths are Git-root-relative.
    // Resolve only that hinted repository, never scan sibling repositories.
    // Failed discovery retains the hint so the ordinary typed probe reports
    // unavailable, rather than treating missing source as current.
    review_repository_root(&hinted).unwrap_or(hinted)
}

pub(super) fn review_repository_root(hint: &Path) -> eyre::Result<PathBuf> {
    let repo = open_review_repository(hint)?;
    Ok(canonicalize(repo.workdir().ok_or_else(|| {
        eyre::eyre!("review requires a working tree")
    })?)?)
}

pub(super) fn resolve_path(invocation_dir: &Path, requested: &Path) -> PathBuf {
    if requested.is_absolute() {
        requested.to_owned()
    } else {
        invocation_dir.join(requested)
    }
}

pub(super) fn resolve_output_path(
    invocation_dir: &Path,
    repository_root: &Path,
    requested: &Path,
) -> eyre::Result<PathBuf> {
    let unresolved = resolve_path(invocation_dir, requested);
    let file_name = unresolved
        .file_name()
        .ok_or_else(|| eyre::eyre!("release-review output path must name a file"))?;
    let requested_parent = unresolved
        .parent()
        .ok_or_else(|| eyre::eyre!("release-review output path has no parent"))?;
    create_dir_all(requested_parent).wrap_err_with(|| {
        format!(
            "could not create release-review directory {}",
            requested_parent.display()
        )
    })?;
    let parent = canonicalize(requested_parent).wrap_err_with(|| {
        format!(
            "could not resolve release-review directory {}",
            requested_parent.display()
        )
    })?;
    if !parent.starts_with(repository_root) {
        return Err(eyre::eyre!(
            "release-review file must live inside repository root {}; requested {}",
            repository_root.display(),
            unresolved.display()
        ));
    }
    Ok(parent.join(file_name))
}
