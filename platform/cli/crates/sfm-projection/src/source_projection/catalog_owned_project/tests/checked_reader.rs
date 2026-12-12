use super::super::checked_input_reader::CheckedInputReader;
#[cfg(test)]
use super::super::checked_input_reader::read_checked;
use super::super::recheck_issue_declarations::recheck_issue_declarations;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::core_catalog::MAX_RECHECK_READ_THREADS;
use crate::source_projection::core_catalog::new_recheck_read_pool;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use crate::source_projection::provenance::sha256;
use crate::source_projection::reference_associations::ReferenceAssociations;
use eyre::Result;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn checked_reader_observes_edits_and_enforces_limits_on_each_read() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let path = fixture.path().join("input");
    fs::write(&path, b"before")?;
    let mut reader = CheckedInputReader::default();
    assert_eq!(reader.read(fixture.path(), "input", 6)?, b"before");
    fs::write(&path, b"edited")?;
    assert_eq!(reader.read(fixture.path(), "input", 6)?, b"edited");
    drop(reader.read(fixture.path(), "input", 5).unwrap_err());
    fs::remove_file(&path)?;
    drop(reader.read(fixture.path(), "input", 6).unwrap_err());
    drop(reader.read(fixture.path(), "../escape", 6).unwrap_err());
    Ok(())
}

#[cfg(windows)]
#[test]
fn checked_reader_holds_ancestry_only_until_pass_ends() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let directory = fixture.path().join("nested");
    fs::create_dir(&directory)?;
    fs::write(directory.join("input"), b"old")?;
    let mut reader = CheckedInputReader::default();
    assert_eq!(reader.read(fixture.path(), "nested/input", 3)?, b"old");
    let moved = fixture.path().join("moved");
    assert!(fs::rename(&directory, &moved).is_err());
    drop(reader);
    fs::rename(&directory, moved)?;
    fs::create_dir(&directory)?;
    fs::write(directory.join("input"), b"new")?;
    assert_eq!(read_checked(fixture.path(), "nested/input", 3)?, b"new");
    Ok(())
}

#[test]
fn parallel_rechecks_read_fresh_bytes_and_report_the_first_ordered_error() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = fixture.path();
    fs::create_dir(root.join("nested"))?;
    let inputs = (0..160)
        .map(|index| (format!("nested/{index:04}"), b"ok".to_vec()))
        .collect::<Vec<_>>();
    for (relative, bytes) in &inputs {
        fs::write(root.join(relative), bytes)?;
    }
    let expected = inputs
        .iter()
        .map(|(relative, bytes)| (relative.as_str(), bytes.as_slice()))
        .collect::<Vec<_>>();
    let mut reader = CheckedInputReader::default();
    let mut phase = ProjectionPreparationPhase::start("fixture/mc-1.19.2", "fresh_read_test");
    let pool = new_recheck_read_pool()?;
    reader.verify_expected(&pool, root, &expected, &mut phase, "changed")?;
    phase.complete();
    assert!(pool.current_num_threads() <= MAX_RECHECK_READ_THREADS);
    #[cfg(windows)]
    assert!(fs::rename(root.join("nested"), root.join("moved")).is_err());
    for relative in ["nested/0099", "nested/0003"] {
        let path = root.join(relative);
        let before = fs::metadata(&path)?;
        fs::write(&path, b"NO")?;
        fs::OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_times(fs::FileTimes::new().set_modified(before.modified()?))?;
        assert_eq!(fs::metadata(&path)?.len(), before.len());
        assert_eq!(fs::metadata(&path)?.modified()?, before.modified()?);
    }
    let mut phase = ProjectionPreparationPhase::start("fixture/mc-1.19.2", "fresh_read_test");
    let error = reader
        .verify_expected(&pool, root, &expected, &mut phase, "changed")
        .unwrap_err();
    assert!(error.to_string().contains("nested/0003"), "{error:?}");
    #[cfg(windows)]
    assert!(fs::rename(root.join("nested"), root.join("moved")).is_err());
    drop(reader);
    fs::rename(root.join("nested"), root.join("moved"))?;
    Ok(())
}

#[test]
fn repeated_issue_declarations_are_read_once_per_pass_and_conflicts_are_rejected() -> Result<()> {
    let fixture = Fixture::new_for_target("1.19.2");
    let key = Fixture::key(0, "dev");
    let mut artifacts = fixture.collect(&key)?.artifacts;
    let bytes = b"shared declaration";
    for artifact in artifacts.values_mut() {
        artifact.related_references = None;
    }
    for artifact in artifacts.values_mut().take(2) {
        artifact.related_references = Some(ReferenceAssociations {
            schema: "sfm:related-references@1".to_owned(),
            references: Vec::new(),
            projection_key: key.clone(),
            context_sha256: sha256(b"context"),
            declarations: BTreeMap::from([("docs/shared.ref".to_owned(), sha256(bytes))]),
            conditions: BTreeMap::new(),
        });
    }
    let mut reads = 0;
    recheck_issue_declarations(&artifacts, |_| {
        reads += 1;
        Ok(bytes.to_vec())
    })?;
    assert_eq!(reads, 1);
    let error =
        recheck_issue_declarations(&artifacts, |_| Ok(b"edited declaration".to_vec())).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("issue declaration source changed")
    );
    artifacts
        .values_mut()
        .nth(1)
        .unwrap()
        .related_references
        .as_mut()
        .unwrap()
        .declarations
        .insert(
            "docs/shared.ref".to_owned(),
            sha256(b"conflicting snapshot"),
        );
    let error = recheck_issue_declarations(&artifacts, |_| Ok(bytes.to_vec())).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("conflicting issue declaration source digests")
    );
    Ok(())
}
