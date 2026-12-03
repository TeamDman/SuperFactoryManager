use super::super::ReviewSessionCreateArgs;
use super::super::ReviewSessionRefreshArgs;
use super::super::read_review_document::read_review_document_at;
use super::super::review_session_status_output::REVIEW_NOT_COMPLETE_EXIT_CODE;
use crate::cli::output::OutputFormat;
use sfm_core::git_fixture;
use sfm_release_review::release_review_materialize;
use sfm_release_review::release_review_v1;
use std::collections::BTreeSet;
use std::fs;
use std::fs::create_dir_all;
use std::fs::read;
use std::path::Path;
use std::path::PathBuf;

#[test]
fn refresh_clears_stale_generation_and_refuses_source_affecting_divergence() {
    let repository = tempfile::tempdir().expect("temporary Git repository");
    git_fixture::init(repository.path());
    create_dir_all(repository.path().join("src")).expect("source directory");
    fs::write(
        repository.path().join("src/Example.java"),
        "class Example { int value() { return 1; } }\n",
    )
    .expect("before source");
    git_fixture::stage(repository.path(), ".");
    git_fixture::commit(repository.path(), "before");
    let before = git_fixture::head(repository.path());
    fs::write(
        repository.path().join("src/Example.java"),
        "class Example { int value() { return 2; } }\n",
    )
    .expect("candidate source");
    git_fixture::stage(repository.path(), ".");
    git_fixture::commit(repository.path(), "candidate");
    let relative = PathBuf::from("docs/reviews/refresh.sfm-review.json");
    ReviewSessionCreateArgs {
        file: relative.clone(),
        branch: "1.19.2".to_owned(),
        before,
        candidate: Some("HEAD".to_owned()),
        working_tree: false,
        scope: vec![],
        exclude: vec![],
        tracked_only: false,
        repository_root: None,
    }
    .invoke_in(repository.path())
    .expect("create review");
    let path = repository.path().join(&relative);
    let mut stale = read_review_document_at(&path).expect("created review");
    stale.producer_generations[0].generation = "git-materializer-v1:stale".to_owned();
    for unit in &mut stale.review_units {
        unit.producer_generation = "git-materializer-v1:stale".to_owned();
    }
    for comment in &mut stale.review_session.comments {
        if comment.provenance.producer == release_review_materialize::PRODUCER_ID {
            comment.provenance.version = "git-materializer-v1:stale".to_owned();
        }
    }
    fs::write(
        &path,
        release_review_v1::to_canonical_json(&stale).expect("stale canonical review"),
    )
    .expect("write stale review");

    let refreshed = ReviewSessionRefreshArgs {
        file: relative.clone(),
    }
    .invoke_in(repository.path())
    .expect("refresh output");
    assert_eq!(refreshed.exit_code(), 0);
    let rendered = refreshed
        .render(Some(OutputFormat::Json), false)
        .expect("refresh JSON")
        .expect("refresh output");
    assert!(rendered.contains("\"outcome\": \"refreshed\""));
    assert!(rendered.contains("git-materializer-v1:stale"));
    let document = read_review_document_at(&path).expect("refreshed document");
    assert_eq!(
        release_review_v1::completion(&document)
            .expect("refreshed completion")
            .stale_producer,
        0
    );
    let generated_ids = document
        .review_session
        .comments
        .iter()
        .filter(|comment| comment.provenance.producer == release_review_materialize::PRODUCER_ID)
        .map(|comment| comment.id.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(generated_ids.len(), document.review_units.len());

    git_fixture::stage(repository.path(), "docs/reviews/refresh.sfm-review.json");
    git_fixture::commit(repository.path(), "review evidence");
    let evidence_only = ReviewSessionRefreshArgs {
        file: relative.clone(),
    }
    .invoke_in(repository.path())
    .expect("review-evidence-only refresh");
    assert_eq!(evidence_only.exit_code(), 0);
    let rendered = evidence_only
        .render(Some(OutputFormat::Json), false)
        .expect("review-evidence refresh JSON")
        .expect("review-evidence refresh output");
    assert!(rendered.contains("review_evidence_only"));

    assert_refresh_refuses_diverged_source(repository.path(), relative, &path);
}

fn assert_refresh_refuses_diverged_source(repository: &Path, relative: PathBuf, path: &Path) {
    let accepted_bytes = read(path).expect("accepted refresh bytes");
    fs::write(
        repository.join("src/Example.java"),
        "class Example { int value() { return 3; } }\n",
    )
    .expect("diverged source");
    git_fixture::stage(repository, "src/Example.java");
    git_fixture::commit(repository, "source divergence");
    let refused = ReviewSessionRefreshArgs { file: relative }
        .invoke_in(repository)
        .expect("typed refresh refusal");
    assert_eq!(refused.exit_code(), REVIEW_NOT_COMPLETE_EXIT_CODE);
    let rendered = refused
        .render(Some(OutputFormat::Json), false)
        .expect("refusal JSON")
        .expect("refusal output");
    assert!(rendered.contains("\"outcome\": \"refused\""));
    assert!(rendered.contains("refresh.repository-diverged"));
    assert!(rendered.contains("source_affecting_divergence"));
    assert_eq!(
        read(path).expect("review bytes after refusal"),
        accepted_bytes,
        "unsafe refresh must not replace the review document"
    );
}
