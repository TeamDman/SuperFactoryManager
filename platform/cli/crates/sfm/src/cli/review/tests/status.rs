use super::super::ReviewSessionFreshnessOutput;
use super::super::ReviewSessionQueryArgs;
use super::super::ReviewSessionStatusArgs;
use super::super::review_session_status_output::REVIEW_NOT_COMPLETE_EXIT_CODE;
use crate::cli::output::OutputFormat;
use sfm_core::git_fixture;
use sfm_release_review::release_review_v1;
use sfm_release_review::release_review_v1::test_support;
use std::fs;
use std::fs::create_dir_all;
use std::fs::read_to_string;
use std::path::PathBuf;

#[test]
fn freshness_schema_is_shared_with_java_without_requiring_the_completion_corpus() {
    let fixture = include_str!(
        "../../../../../../../../docs/architecture/fixtures/release-review-freshness-v1.json"
    );
    let output: ReviewSessionFreshnessOutput =
        facet_json::from_str(fixture).expect("shared freshness schema");
    assert_eq!(output.schema, "sfm.release-review-freshness/1");
    let lane = &output.repository_relationships[0];
    assert_eq!(
        lane.working_tree
            .as_ref()
            .expect("working tree")
            .source_dirty,
        Some(true)
    );
    assert_eq!(
        lane.ambient_head.as_deref(),
        lane.candidate_commit.as_deref()
    );
}

#[test]
fn query_and_status_use_typed_output_and_fail_closed_exit_status() {
    let directory = tempfile::tempdir().expect("temporary review directory");
    let ready_path = directory.path().join("ready.sfm-review.json");
    fs::write(
        &ready_path,
        release_review_v1::to_canonical_json(&test_support::exact_document())
            .expect("ready fixture"),
    )
    .expect("write ready fixture");

    let query = ReviewSessionQueryArgs {
        file: PathBuf::from("ready.sfm-review.json"),
        expression: vec![
            "#approved".to_owned(),
            "intersect".to_owned(),
            "1.19.2".to_owned(),
            "HEAD".to_owned(),
        ],
    }
    .invoke_in(directory.path())
    .expect("query should succeed");
    let rendered = query
        .render(Some(OutputFormat::Json), false)
        .expect("query JSON")
        .expect("query output");
    assert!(rendered.contains("#approved intersect 1.19.2 HEAD"));
    assert!(rendered.contains("unit-1"));

    let unavailable_repository = ReviewSessionStatusArgs {
        file: PathBuf::from("ready.sfm-review.json"),
    }
    .invoke_in(directory.path())
    .expect("missing repository should produce a typed fail-closed report");
    assert_eq!(
        unavailable_repository.exit_code(),
        REVIEW_NOT_COMPLETE_EXIT_CODE
    );
    let rendered = unavailable_repository
        .render(Some(OutputFormat::Json), false)
        .expect("status JSON")
        .expect("status output");
    assert!(rendered.contains("source_affecting_divergence"));
    assert!(rendered.contains("ambient.repository-unavailable"));

    let incomplete_path = directory.path().join("incomplete.sfm-review.json");
    fs::write(
        &incomplete_path,
        release_review_v1::to_canonical_json(&test_support::in_progress_document())
            .expect("incomplete fixture"),
    )
    .expect("write incomplete fixture");
    let incomplete = ReviewSessionStatusArgs {
        file: PathBuf::from("incomplete.sfm-review.json"),
    }
    .invoke_in(directory.path())
    .expect("incomplete status report should still render");
    assert_eq!(incomplete.exit_code(), REVIEW_NOT_COMPLETE_EXIT_CODE);

    let stale_path = directory.path().join("stale.sfm-review.json");
    fs::write(
        &stale_path,
        release_review_v1::to_canonical_json(&test_support::stale_document())
            .expect("stale fixture"),
    )
    .expect("write stale fixture");
    let stale = ReviewSessionStatusArgs {
        file: PathBuf::from("stale.sfm-review.json"),
    }
    .invoke_in(directory.path())
    .expect("stale status report should still render");
    assert_eq!(stale.exit_code(), REVIEW_NOT_COMPLETE_EXIT_CODE);
}

#[test]
fn status_accepts_exact_and_review_evidence_only_ambient_commits() {
    let repository = tempfile::tempdir().expect("temporary Git repository");
    git_fixture::init(repository.path());
    fs::write(repository.path().join("README.md"), "candidate\n").expect("candidate content");
    git_fixture::stage(repository.path(), ".");
    git_fixture::commit(repository.path(), "candidate");
    let candidate = git_fixture::head(repository.path());
    let tree = gix::open(repository.path())
        .unwrap()
        .head_tree_id()
        .unwrap()
        .to_string();
    let relative_review_path = PathBuf::from("docs/reviews/ready.sfm-review.json");
    let review_path = repository.path().join(&relative_review_path);
    create_dir_all(review_path.parent().expect("review parent")).expect("create review directory");
    let mut document = test_support::fully_reviewed_document();
    let binding = &mut document.repository_bindings[0];
    binding.root_hint = ".".to_owned();
    binding.before_commit.clone_from(&candidate);
    binding.before_tree.clone_from(&tree);
    binding.candidate_commit = Some(candidate.clone());
    binding.candidate_tree = Some(tree);
    binding.review_evidence_paths = vec![relative_review_path.to_string_lossy().replace('\\', "/")];
    fs::write(
        &review_path,
        release_review_v1::to_canonical_json(&document).expect("canonical ready document"),
    )
    .expect("write review document");

    let exact = ReviewSessionStatusArgs {
        file: relative_review_path.clone(),
    }
    .invoke_in(repository.path())
    .expect("exact status");
    assert_eq!(exact.exit_code(), 0);
    let exact_json = exact
        .render(Some(OutputFormat::Json), false)
        .expect("exact JSON")
        .expect("exact output");
    assert!(exact_json.contains("\"classification\": \"exact\""));
    assert!(exact_json.contains("\"source_dirty\": false"));

    let untracked = repository.path().join("NewUncommitted.java");
    fs::write(&untracked, "class NewUncommitted {}\n").expect("untracked source");
    let dirty = ReviewSessionStatusArgs {
        file: relative_review_path.clone(),
    }
    .invoke_in(repository.path())
    .expect("dirty status");
    assert_eq!(dirty.exit_code(), REVIEW_NOT_COMPLETE_EXIT_CODE);
    let dirty_json = dirty
        .render(Some(OutputFormat::Json), false)
        .expect("dirty JSON")
        .expect("dirty output");
    assert!(dirty_json.contains("\"classification\": \"exact\""));
    assert!(dirty_json.contains("\"source_dirty\": true"));
    assert!(dirty_json.contains("NewUncommitted.java"));
    assert!(dirty_json.contains("\"status\": \"stale\""));
    assert_eq!(git_fixture::head(repository.path()), candidate);
    assert_eq!(
        read_to_string(&review_path).expect("unchanged review"),
        release_review_v1::to_canonical_json(&document).expect("canonical original")
    );
    fs::remove_file(&untracked).expect("remove disposable source fixture");

    git_fixture::stage(repository.path(), ".");
    git_fixture::commit(repository.path(), "review evidence");
    let evidence_only = ReviewSessionStatusArgs {
        file: relative_review_path,
    }
    .invoke_in(repository.path())
    .expect("evidence-only status");
    assert_eq!(evidence_only.exit_code(), 0);
    let evidence_json = evidence_only
        .render(Some(OutputFormat::Json), false)
        .expect("evidence JSON")
        .expect("evidence output");
    assert!(evidence_json.contains("\"classification\": \"review_evidence_only\""));
    assert!(evidence_json.contains("docs/reviews/ready.sfm-review.json"));
}
