use super::super::ReviewSessionCreateArgs;
use super::super::read_review_document::read_review_document_at;
#[cfg(windows)]
use super::super::repository_relationships::inspect_repository_relationships;
use crate::cli::output::OutputFormat;
use sfm_core::git_fixture;
use sfm_release_review::release_review_ledger::parse;
use sfm_release_review::release_review_v1;
use std::fs;
#[cfg(windows)]
use std::fs::canonicalize;
use std::fs::create_dir_all;
use std::fs::read;
use std::fs::read_to_string;
use std::path::PathBuf;

#[test]
#[cfg(windows)]
fn working_tree_creation_roundtrips_without_committing_or_clobbering() {
    let repository = tempfile::tempdir().unwrap();
    git_fixture::init(repository.path());
    fs::create_dir(repository.path().join("src")).unwrap();
    fs::write(repository.path().join("src/A.java"), "class A {}\n").unwrap();
    git_fixture::stage(repository.path(), ".");
    git_fixture::commit(repository.path(), "baseline");
    let head = git_fixture::head(repository.path());
    let index = read(repository.path().join(".git/index")).unwrap();
    fs::write(repository.path().join("src/New.java"), "class New {}\n").unwrap();
    let args = || ReviewSessionCreateArgs {
        file: "capture.sfm-review.json".into(),
        branch: "1.19.2".into(),
        before: "HEAD".into(),
        candidate: None,
        working_tree: true,
        scope: vec!["src".into()],
        exclude: vec![],
        tracked_only: false,
        repository_root: None,
    };
    let output = args()
        .invoke_in(repository.path())
        .unwrap()
        .render(Some(OutputFormat::Json), false)
        .unwrap()
        .unwrap();
    assert!(output.contains("working_tree_capture"));
    assert!(!output.contains("candidate_commit"));
    let path = repository.path().join("capture.sfm-review.json");
    let saved = read_to_string(&path).unwrap();
    let review = release_review_v1::parse(&saved).unwrap();
    assert_eq!(review.review_units.len(), 1);
    assert_eq!(
        review.review_units[0].path_after.as_deref(),
        Some("src/New.java")
    );
    drop(args().invoke_in(repository.path()).unwrap_err());
    assert_eq!(saved, read_to_string(&path).unwrap());
    let nested = repository.path().join("review-copies/nested");
    create_dir_all(&nested).unwrap();
    let copied = nested.join("renamed.sfm-review.json");
    fs::copy(&path, &copied).unwrap();
    let relationships =
        inspect_repository_relationships(&nested, &copied, &review.repository_bindings)
            .expect("repository relationships");
    assert_eq!(
        relationships[0].capture_scope_matches,
        Some(true),
        "{relationships:?}"
    );
    assert!(
        relationships[0]
            .working_tree
            .as_ref()
            .unwrap()
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "capture.scope-exact")
    );
    fs::write(
        repository.path().join("src/New.java"),
        "class New { int changed; }\n",
    )
    .unwrap();
    let changed = inspect_repository_relationships(&nested, &copied, &review.repository_bindings)
        .expect("repository relationships");
    assert_eq!(changed[0].capture_scope_matches, Some(false));
    assert!(
        changed[0]
            .working_tree
            .as_ref()
            .unwrap()
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "capture.scope-changed"
                && diagnostic.message.contains("empty array does not mean"))
    );
    assert!(changed[0].diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "ambient.head-exact"
            && diagnostic
                .message
                .contains("observed when disk was captured")
    }));
    assert_eq!(
        canonicalize(&relationships[0].repository_root).unwrap(),
        canonicalize(repository.path()).unwrap(),
    );
    assert_eq!(saved, read_to_string(&copied).unwrap());
    assert_eq!(head, git_fixture::head(repository.path()));
    assert_eq!(index, read(repository.path().join(".git/index")).unwrap());
    let mut invalid = args();
    invalid.candidate = Some("HEAD".into());
    drop(invalid.invoke_in(repository.path()).unwrap_err());
}

#[test]
fn creation_pins_a_real_git_range_reconciles_it_and_refuses_to_clobber() {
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
    let candidate = git_fixture::head(repository.path());
    let output = PathBuf::from("docs/reviews/before-to-head.sfm-review.json");
    let create = || ReviewSessionCreateArgs {
        file: output.clone(),
        branch: "1.19.2".to_owned(),
        before: before.clone(),
        candidate: Some("HEAD".to_owned()),
        working_tree: false,
        scope: vec![],
        exclude: vec![],
        tracked_only: false,
        repository_root: None,
    };

    let rendered = create()
        .invoke_in(repository.path())
        .expect("real Git review should materialize")
        .render(Some(OutputFormat::Json), false)
        .expect("creation output JSON")
        .expect("creation output");
    assert!(rendered.contains(&candidate));
    assert!(rendered.contains("\"reconciliation_complete\": true"));
    let review_path = repository.path().join(&output);
    let document =
        release_review_v1::parse(&read_to_string(&review_path).expect("portable review file"))
            .expect("canonical release-review document");
    assert_eq!(document.repository_bindings[0].before_commit, before);
    assert_eq!(
        document.repository_bindings[0].git_candidate().unwrap(),
        candidate
    );
    assert_eq!(document.review_units.len(), 1);
    assert!(
        create().invoke_in(repository.path()).is_err(),
        "existing file must not be replaced"
    );
}

#[test]
fn target_only_creation_is_small_and_resolution_preserves_file_and_git_index() {
    let repository = tempfile::tempdir().unwrap();
    git_fixture::init(repository.path());
    fs::write(repository.path().join("A.java"), "class A {}\n").unwrap();
    git_fixture::stage(repository.path(), ".");
    git_fixture::commit(repository.path(), "baseline");
    let index = read(repository.path().join(".git/index")).unwrap();
    fs::write(
        repository.path().join("New.java"),
        "// do not persist browsing bytes\n".repeat(3000),
    )
    .unwrap();
    let args = || ReviewSessionCreateArgs {
        file: "live.sfm-review.json".into(),
        branch: "1.19.2".into(),
        before: "HEAD".into(),
        candidate: None,
        working_tree: true,
        scope: vec![".".into()],
        exclude: vec![],
        tracked_only: false,
        repository_root: None,
    };
    args().invoke_ledger_in(repository.path()).unwrap();
    let file = repository.path().join("live.sfm-review.json");
    let text = read_to_string(&file).unwrap();
    assert!(text.len() < 2500, "new ledger size: {}", text.len());
    let ledger = parse(&text).unwrap();
    assert!(!ledger.state.review_session.title.contains("HEAD"));
    assert!(
        ledger
            .state
            .review_session
            .title
            .contains(&ledger.targets[0].before_commit)
    );
    assert!(
        ledger
            .state
            .review_session
            .title
            .ends_with("live working tree")
    );
    assert_eq!(ledger.evidence.documents.len(), 0);
    assert_eq!(ledger.state.review_session.comments.len(), 0);
    let resolved = read_review_document_at(&file).unwrap();
    assert_eq!(1, resolved.review_units.len());
    assert_eq!(
        Some("New.java"),
        resolved.review_units[0].path_after.as_deref()
    );
    assert_eq!(text, read_to_string(&file).unwrap());
    assert_eq!(index, read(repository.path().join(".git/index")).unwrap());
    assert!(
        args().invoke_ledger_in(repository.path()).is_err(),
        "creation cannot replace an existing review"
    );
}
