use super::record_output::SCHEMA;
use super::record_output::stamp;
use super::record_output::write_new_json;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
struct JarPreservation {
    schema: String,
    projection: String,
    source: String,
    retained: String,
    recorded_utc: String,
}

pub(super) fn preserve_generated_jar(
    state_root: &Path,
    key: &str,
    libs: &Path,
    run_id: &str,
    fresh: bool,
) -> Result<Option<PathBuf>> {
    let jars = generated_jars(libs)?;
    ensure!(
        jars.len() <= 1,
        "multiple canonical generated JARs in {}",
        libs.display()
    );
    let Some(source) = jars.into_iter().next() else {
        return Ok(None);
    };
    ensure!(
        !fresh,
        "fresh JAR validation requires a clean destination: {}",
        source.display()
    );
    let name = source
        .file_name()
        .ok_or_else(|| eyre::eyre!("generated JAR has no filename"))?
        .to_string_lossy();
    let retained = libs.join(format!("{name}.pre-native-{run_id}"));
    ensure!(
        !retained.exists(),
        "retained JAR collision: {}",
        retained.display()
    );
    let manifests = state_root
        .join("preserved-jars")
        .join(key.replace('/', "_"));
    fs::create_dir_all(&manifests)?;
    write_new_json(
        &manifests.join(format!("{run_id}.json")),
        &JarPreservation {
            schema: SCHEMA.to_owned(),
            projection: key.to_owned(),
            source: source.display().to_string(),
            retained: retained.display().to_string(),
            recorded_utc: stamp(),
        },
    )?;
    fs::rename(&source, &retained)
        .wrap_err_with(|| format!("retaining {} at {}", source.display(), retained.display()))?;
    Ok(Some(retained))
}

pub(super) fn generated_jars(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    Ok(fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with("rust.jar"))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::preserve_generated_jar;
    use std::fs;
    #[test]
    fn packaging_preserves_prior_jar_without_reading_it_for_receipt_reuse() {
        let root = tempfile::tempdir().unwrap();
        let libs = root.path().join("build/libs");
        fs::create_dir_all(&libs).unwrap();
        let jar = libs.join("sfm-rust.jar");
        fs::write(&jar, b"previous package").unwrap();
        drop(preserve_generated_jar(root.path(), "test/target", &libs, "one", true).unwrap_err());
        assert!(jar.is_file());
        let retained = preserve_generated_jar(root.path(), "test/target", &libs, "two", false)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(retained).unwrap(), b"previous package");
        assert!(!jar.exists());
        assert!(
            root.path()
                .join("preserved-jars/test_target/two.json")
                .is_file()
        );
    }
}
