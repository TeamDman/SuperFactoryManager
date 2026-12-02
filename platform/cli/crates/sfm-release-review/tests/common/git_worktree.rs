use gix::progress::Discard;
use std::path::Path;

pub fn clean(root: &Path) -> bool {
    let repo = super::git_fixture::open(root);
    repo.status(Discard)
        .unwrap()
        .into_iter([])
        .unwrap()
        .next()
        .transpose()
        .unwrap()
        .is_none()
}
