use crate::jar_build::SourceJarPath;
use crate::jar_build::SourceOutputCacheRoot;
use crate::jar_build::SourceOutputLayout;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::LoaderToolchainKind;
use crate::jar_build::source_output_filetree::materialize as materialize_source_filetree;
use crate::source_archive::extracted_tree_matches_archive;
use crate::source_archive::matches_catalog_source_identity;
use eyre::Result;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use tempfile::NamedTempFile;

pub(in crate::jar_build::engine) fn write_source_outputs(
    plans: &[BuildPlan],
    layout: SourceOutputLayout,
    writer: &mut (impl Write + ?Sized),
) -> Result<()> {
    for plan in plans {
        if plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev
            && plan.identity.is_catalog_owned()
        {
            // Printed and, for filetree layout, materialized while the native
            // producer's verified source input was still held.
            continue;
        }
        let source_jar = transformed_source_output_jar(plan)?;
        let output = match layout {
            SourceOutputLayout::Jar => source_jar.into_path_buf(),
            SourceOutputLayout::Filetree => materialize_source_filetree(
                &SourceOutputCacheRoot::new(plan.cache_dir.clone()),
                &source_jar,
            )?
            .into_path_buf(),
        };
        writeln!(writer, "{}", output.display())?;
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn publish_catalog_platform_source(
    plans: &[BuildPlan],
    tree: &Path,
    expected_sha256: &str,
) -> Result<()> {
    eyre::ensure!(
        plans.len() == 1,
        "catalog platform source requires one projection"
    );
    if plans[0].loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        // The held NeoForm producer published inside its reader lifetime.

        let source = tree.with_extension("jar");
        eyre::ensure!(
            matches_catalog_source_identity(&source, expected_sha256)?
                && extracted_tree_matches_archive(&source, tree)?,
            "held NeoForm source publication changed after consumption"
        );
        Ok(())
    } else {
        let source = transformed_source_output_jar(&plans[0])?;
        publish_checked_catalog_source_archive(source.as_path(), tree, expected_sha256)
    }
}

pub(in crate::jar_build::engine) fn publish_checked_catalog_source_archive(
    source: &Path,
    tree: &Path,
    expected_sha256: &str,
) -> Result<()> {
    eyre::ensure!(
        tree.extension()
            .is_some_and(|extension| extension == "filetree"),
        "catalog platform source destination must be a filetree"
    );
    let bytes = fs::read(source)?;
    eyre::ensure!(
        matches_catalog_source_identity(source, expected_sha256)?,
        "catalog platform source JAR differs from its locked SHA-256"
    );
    let jar = tree.with_extension("jar");
    let parent = jar
        .parent()
        .ok_or_else(|| eyre::eyre!("source destination has no parent"))?;
    fs::create_dir_all(parent)?;
    match fs::symlink_metadata(&jar) {
        Ok(metadata) => eyre::ensure!(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            "catalog platform source destination is not a plain file"
        ),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let mut pending = NamedTempFile::new_in(parent)?;
            pending.write_all(&bytes)?;
            pending.as_file().sync_all()?;
            match pending.persist_noclobber(&jar) {
                Ok(_) => {}
                Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.error.into()),
            }
        }
        Err(error) => return Err(error.into()),
    }
    eyre::ensure!(
        matches_catalog_source_identity(&jar, expected_sha256)?,
        "existing catalog platform source JAR differs from its locked SHA-256"
    );
    let materialized = materialize_source_filetree(
        &SourceOutputCacheRoot::new(parent.to_path_buf()),
        &SourceJarPath::new(jar),
    )?;
    eyre::ensure!(
        materialized.as_path() == tree,
        "catalog source filetree path changed"
    );
    Ok(())
}

fn transformed_source_output_jar(plan: &BuildPlan) -> Result<SourceJarPath> {
    let path = match plan.loader_toolchain.kind {
        LoaderToolchainKind::NeoGradleUserdev => plan
            .cache_dir
            .join("neoform")
            .join(plan.minecraft_version.as_str())
            .join("classes")
            .join("gameSourcesWithNeoForge.jar"),
        LoaderToolchainKind::ForgeGradleForge | LoaderToolchainKind::ForgeGradleNeoForgeGroup => {
            plan.cache_dir
                .join("forge")
                .join(plan.minecraft_version.as_str())
                .join("sources")
                .join("combined-deobfuscated.jar")
        }
    };
    if !path.is_file() {
        eyre::bail!(
            "Transformed source jar was not produced for {}: {}",
            plan.target_label(),
            path.display()
        );
    }
    Ok(SourceJarPath::new(path))
}

#[cfg(test)]
mod catalog_source_publication_tests {
    use super::publish_checked_catalog_source_archive;
    use crate::source_archive::extracted_tree_matches_archive;
    use crate::source_projection::provenance::sha256;
    use eyre::Result;
    use std::fs;
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    fn source_jar(path: &Path, entry: &str) -> Result<()> {
        let mut archive = ZipWriter::new(File::create(path)?);
        archive.start_file(entry, SimpleFileOptions::default())?;
        archive.write_all(b"class Example {}")?;
        archive.finish()?;
        Ok(())
    }

    #[test]
    fn checks_source_archive_tree_and_missing_input() -> Result<()> {
        let temporary = tempfile::tempdir()?;
        let source = temporary.path().join("producer.jar");
        let tree = temporary.path().join("shared/platform.filetree");
        source_jar(&source, "src/Example.java")?;
        let expected = sha256(&fs::read(&source)?);
        publish_checked_catalog_source_archive(&source, &tree, &expected)?;
        publish_checked_catalog_source_archive(&source, &tree, &expected)?;
        assert!(extracted_tree_matches_archive(
            &tree.with_extension("jar"),
            &tree
        )?);
        fs::write(tree.join("src/Example.java"), b"tampered")?;
        assert!(publish_checked_catalog_source_archive(&source, &tree, &expected).is_err());
        assert_eq!(fs::read(tree.join("src/Example.java"))?, b"tampered");
        fs::remove_file(&source)?;
        assert!(publish_checked_catalog_source_archive(&source, &tree, &expected).is_err());

        let unsafe_jar = temporary.path().join("unsafe.jar");
        source_jar(&unsafe_jar, "../outside.java")?;
        let unsafe_hash = sha256(&fs::read(&unsafe_jar)?);
        let unsafe_tree = temporary.path().join("unsafe/platform.filetree");
        assert!(
            publish_checked_catalog_source_archive(&unsafe_jar, &unsafe_tree, &unsafe_hash)
                .is_err()
        );
        assert!(!unsafe_tree.exists());
        assert!(!temporary.path().join("outside.java").exists());
        Ok(())
    }
}
