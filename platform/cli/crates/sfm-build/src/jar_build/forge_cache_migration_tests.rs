use super::*;
use std::io::Write as _;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[test]
fn adopted_jars_reject_a_changed_class_or_directory_resource() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let write = |name: &str, directory: &str, class: &[u8]| -> Result<PathBuf> {
        let entry = fixture.path().join(name);
        let payload = entry.join("payload");
        fs::create_dir_all(&payload)?;
        let mut jar = ZipWriter::new(fs::File::create(payload.join("remapped.jar"))?);
        jar.add_directory(directory, SimpleFileOptions::default())?;
        jar.start_file("Fixture.class", SimpleFileOptions::default())?;
        jar.write_all(class)?;
        jar.finish()?;
        project_compilation_cache::record(
            &entry,
            &entry.join("inputs.sha256"),
            name,
            &[("payload", &payload)],
            || Ok(()),
        )?;
        Ok(entry)
    };
    let original = write("original", "empty/", b"first")?;
    let other_class = write("other-class", "empty/", b"other")?;
    let other_directory = write("other-directory", "moved/", b"first")?;
    assert!(require_equivalent_outputs(&original, &other_class).is_err());
    assert!(require_equivalent_outputs(&original, &other_directory).is_err());
    Ok(())
}

#[test]
fn adoption_preserves_files_recovers_interrupted_publication_and_reseals_remaps() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let store = fixture.path().join("dependency-remap-v1");
    let previous = format!("sha256:{}", "a".repeat(64));
    let current = format!("sha256:{}", "f".repeat(64));
    let entry = store.join(&previous[7..]).join("entry-example");
    let payload = entry.join("payload");
    fs::create_dir_all(&payload)?;
    fs::write(payload.join("specialsource.jar"), b"first")?;
    fs::write(payload.join("remapped.jar"), b"second")?;
    project_compilation_cache::record(
        &entry,
        &entry.join("inputs.sha256"),
        &previous,
        &[("payload", &payload)],
        || Ok(()),
    )?;
    assert!(managed_remap_receipt::matches_or_seals(
        &entry,
        &previous,
        &|| Ok(())
    )?);
    let cancel = CancellationToken::new();
    let generation = "6".repeat(64);
    let (changed, adopted) = import(
        &store,
        &store,
        &generation,
        "mc-1.19.2-test-artifact",
        &current,
        || Ok(entry.clone()),
        &cancel,
    )?;
    assert!(changed);
    assert!(!entry.try_exists()?);
    assert!(managed_remap_receipt::matches_or_seals(
        &adopted,
        &current,
        &|| Ok(())
    )?);
    fs::write(adopted.join("inputs.sha256"), previous.as_bytes())?;
    fs::write(adopted.join("managed-remap.sealed"), b"interrupted")?;
    let missing = || {
        eyre::bail!("Legacy lookup must not run after the directory moved");
    };
    assert!(
        import(
            &store,
            &store,
            &generation,
            "mc-1.19.2-test-artifact",
            &current,
            missing,
            &cancel
        )?
        .0
    );
    assert!(
        !import(
            &store,
            &store,
            &generation,
            "mc-1.19.2-test-artifact",
            &current,
            missing,
            &cancel
        )?
        .0
    );
    assert!(managed_remap_receipt::matches_or_seals(
        &adopted,
        &current,
        &|| Ok(())
    )?);
    Ok(())
}
