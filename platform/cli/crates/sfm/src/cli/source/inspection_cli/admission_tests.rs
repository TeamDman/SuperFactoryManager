use super::*;
use std::io::Cursor;
use zip::write::SimpleFileOptions;

#[test]
fn duplicate_members_cannot_hide_in_the_zip_reader_index() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for name in ["A.class", "B.class"] {
        writer
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"fixture").unwrap();
    }
    let mut bytes = writer.finish().unwrap().into_inner();
    for i in 0..bytes.len() - 7 {
        if bytes[i..].starts_with(b"B.class") {
            bytes[i] = b'A';
        }
    }
    let error = entries_for_inspection(&bytes).unwrap_err();
    assert!(error.to_string().contains("Duplicate"), "{error}");
}

#[test]
fn imported_views_must_match_archive_identity_and_actual_member_changes() {
    let members = BTreeMap::from([("Same.class".to_owned(), vec![7])]);
    let digest = sha256(&[7]).trim_start_matches("sha256:").to_owned();
    let mut evidence = ClassEvidence {
        schema: "sfm:jar-class-evidence@1".into(),
        projection: "fixture".into(),
        baseline_sha256: "old".into(),
        candidate_sha256: "new".into(),
        tool: "fixture".into(),
        classes: vec![ClassEntry {
            path: "Same.class".into(),
            status: "representation".into(),
            added: 0,
            removed: 0,
            before: "old".into(),
            after: "new".into(),
            debug_before: String::new(),
            debug_after: String::new(),
            before_sha256: digest.clone(),
            after_sha256: digest,
        }],
    };
    let check = |e: &ClassEvidence| {
        checked_class_evidence(
            facet_json::to_string(e).unwrap().as_bytes(),
            "old",
            "new",
            &members,
            &members,
        )
    };
    assert!(
        check(&evidence)
            .unwrap_err()
            .to_string()
            .contains("contradicts")
    );
    evidence.classes[0].status = "unchanged".into();
    check(&evidence).unwrap();
    evidence.baseline_sha256 = "unrelated".into();
    assert!(
        check(&evidence)
            .unwrap_err()
            .to_string()
            .contains("different JAR")
    );
}
