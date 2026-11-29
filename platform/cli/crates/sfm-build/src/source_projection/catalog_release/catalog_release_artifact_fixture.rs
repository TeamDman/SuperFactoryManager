use super::CatalogReleaseArtifactReceipt;
use super::catalog_release_fixture::CatalogReleaseFixture;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::expand_catalog_release_metadata;
use crate::source_projection::catalog_owned_project::collect_catalog_project;
use eyre::Result;
use std::fs;
use std::fs::File;
use std::io::Write as _;
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn fixture_class(java_major: u16) -> Result<Vec<u8>> {
    let mut bytes = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0];
    bytes.extend((java_major + 44).to_be_bytes());
    bytes.extend(5_u16.to_be_bytes());
    for (name, index) in [("ca/teamdman/sfm/SFM", 1_u16), ("java/lang/Object", 3)] {
        bytes.push(1);
        bytes.extend(u16::try_from(name.len())?.to_be_bytes());
        bytes.extend(name.as_bytes());
        bytes.push(7);
        bytes.extend(index.to_be_bytes());
    }
    for value in [0x21_u16, 2, 4, 0, 0, 0, 0] {
        bytes.extend(value.to_be_bytes());
    }
    Ok(bytes)
}

pub(super) fn fixture_entries(fixture: &CatalogReleaseFixture) -> Result<Vec<(String, Vec<u8>)>> {
    let metadata = fixture.prepare()?;
    let project =
        collect_catalog_project(fixture.repository(), fixture.repository(), &fixture.key)?
            .check_current()?;
    let loader_metadata = if matches!(metadata.target_id(), "1.21.0" | "1.21.1" | "26.1.2") {
        "META-INF/neoforge.mods.toml"
    } else {
        "META-INF/mods.toml"
    };
    let expanded = expand_catalog_release_metadata(
        project
            .selected_input(&format!("src/main/resources/{loader_metadata}"))?
            .output_bytes(),
        project.selected_input("gradle.properties")?.output_bytes(),
    )?;
    Ok(vec![
        (
            "ca/teamdman/sfm/SFM.class".to_owned(),
            fixture_class(metadata.java_major())?,
        ),
        (loader_metadata.to_owned(), expanded),
    ])
}

pub(super) fn write_archive(
    fixture: &CatalogReleaseFixture,
    relative: &str,
    entries: &[(String, Vec<u8>)],
) -> Result<()> {
    let path = fixture.root().join(relative);
    fs::create_dir_all(
        path.parent()
            .ok_or_else(|| eyre::eyre!("fixture JAR path has no parent"))?,
    )?;
    let mut archive = ZipWriter::new(File::create(path)?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in entries {
        archive.start_file(name, options)?;
        archive.write_all(bytes)?;
    }
    archive.finish()?.sync_all()?;
    Ok(())
}

/// Synthetic successful-native boundary for tests only. Production can create
/// the receipt only from the native package executor with its schema-4 lock.
/// # Errors
/// Returns an error if the fixture JAR or its matching receipt cannot be written.
pub fn write_fixture_artifact(fixture: &CatalogReleaseFixture, relative: &str) -> Result<()> {
    write_archive(fixture, relative, &fixture_entries(fixture)?)?;
    CatalogReleaseArtifactReceipt::capture_fixture(
        &fixture.request(&fixture.key)?,
        relative,
        &CancellationToken::new(),
    )
}
