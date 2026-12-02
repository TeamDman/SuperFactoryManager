use super::build_snapshot_receipt::ensure_owned_directory;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::source_projection::ProjectionName;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::checked_path::checked_file;
use eyre::Result;
use eyre::ensure;
use std::fs;
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

pub(crate) const RECEIPT: &str = "receipt.json";

fn coordinate_directory(coordinate: &str) -> Result<String> {
    let parts = coordinate.split(':').collect::<Vec<_>>();
    ensure!(
        (3..=4).contains(&parts.len())
            && parts.iter().all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b".-_+@".contains(&b))
            }),
        "Invalid producer Maven coordinate"
    );
    let relative = format!("producer-outputs/{}", parts.join("/"));
    ProjectionName::validate(&relative)?;
    Ok(relative)
}

fn number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("generation-")?;
    let n = digits.parse::<u32>().ok()?;
    (n != 0 && digits == n.to_string()).then_some(n)
}

/// Historical producer output paths have no numbered parent.
/// # Errors
/// Returns an error if the producer generation cannot be read or allocated.
pub fn number_for(relative: &Path, coordinate: Option<&str>) -> Result<Option<u32>> {
    if !relative.starts_with("producer-outputs") {
        return Ok(None);
    }
    let parent = relative
        .parent()
        .ok_or_else(|| eyre::eyre!("Missing producer output parent"))?;
    let Some(name) = parent
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| n.starts_with("generation-"))
    else {
        return Ok(None);
    };
    let n = number(name).ok_or_else(|| eyre::eyre!("Invalid producer generation number"))?;
    let expected = coordinate_directory(
        coordinate.ok_or_else(|| eyre::eyre!("Missing producer output coordinate"))?,
    )?;
    ensure!(
        parent.parent() == Some(Path::new(&expected)),
        "Producer output directory differs from its Maven coordinate"
    );
    validate_filename(
        relative
            .file_name()
            .and_then(|f| f.to_str())
            .ok_or_else(|| eyre::eyre!("Invalid producer filename"))?,
    )?;
    Ok(Some(n))
}

fn validate_filename(filename: &str) -> Result<()> {
    ensure!(
        Path::new(filename).file_name().and_then(|f| f.to_str()) == Some(filename)
            && !filename.contains(['/', '\\'])
            && filename.to_ascii_lowercase().ends_with(".jar"),
        "Invalid producer JAR name"
    );
    ProjectionName::validate(filename)
}

/// Return a portable path relative to the Minecraft toolchain cache.
/// # Errors
/// Returns an error if the generation or its receipt cannot be published.
pub fn publish(
    cache: &Path,
    coordinate: &str,
    filename: &str,
    selected: Option<u32>,
    receipt: &[u8],
    jar: &[u8],
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    validate_filename(filename)?;
    let relative = coordinate_directory(coordinate)?;
    cancel.bail_if_cancelled()?;
    fs::create_dir_all(cache)?;
    let cache = checked_directory(cache)?;
    let parent = cache.join(&relative);
    ensure_owned_directory(&cache, &parent)?;
    let lock = parent.join("import.lock");
    if lock.try_exists()? {
        checked_file(&parent, "import.lock")?;
    }
    let _writer = ArtifactLock::acquire_with_cancellation(
        &lock,
        format!("import {coordinate}"),
        cancel.clone(),
    )?;
    let mut generations = Vec::new();
    for item in fs::read_dir(&parent)? {
        cancel.bail_if_cancelled()?;
        let item = item?;
        let name = item.file_name();
        let Some(name) = name.to_str().filter(|s| s.starts_with("generation-")) else {
            continue;
        };
        let n = number(name)
            .ok_or_else(|| eyre::eyre!("Invalid producer generation in {}", parent.display()))?;
        generations.push(n);
    }
    generations.sort_unstable();
    for &n in &generations {
        if selected.is_some_and(|selected| selected != n) {
            continue;
        }
        let directory = checked_directory(&parent.join(format!("generation-{n}")))?;
        let path = checked_file(&directory, RECEIPT)?;
        let mut existing = Vec::new();
        fs::File::open(path)?
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut existing)?;
        if existing != receipt {
            ensure!(
                selected.is_none(),
                "Generation {n} already has a different producer receipt"
            );
            continue;
        }
        let output = checked_file(&directory, filename)?;
        ensure!(
            fs::metadata(&output)?.len() == jar.len() as u64 && fs::read(output)? == jar,
            "Generation {n} already contains different producer output bytes"
        );
        return Ok(Path::new(&relative)
            .join(format!("generation-{n}"))
            .join(filename));
    }
    let n = match selected {
        Some(n) if n > 0 => n,
        Some(_) => {
            eyre::bail!("Generation zero is invalid");
        }
        None => generations
            .last()
            .copied()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| eyre::eyre!("Producer generations exhausted"))?,
    };
    let stage = tempfile::Builder::new()
        .prefix(".pending-")
        .tempdir_in(&parent)?;
    for (name, bytes) in [(filename, jar), (RECEIPT, receipt)] {
        let mut file = fs::File::create_new(stage.path().join(name))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    cancel.bail_if_cancelled()?;
    let generation = format!("generation-{n}");
    fs::rename(stage.path(), parent.join(&generation))?;
    Ok(Path::new(&relative).join(generation).join(filename))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    const COORD: &str = "mekanism:Mekanism:26.1.2-10.8.0.86";

    #[test]
    fn same_filename_separate_producers_and_retries_keep_the_original_numbers() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let token = CancellationToken::new();
        let add = |receipt: &[u8], jar: &[u8], selected| {
            publish(root, COORD, "main.jar", selected, receipt, jar, &token)
        };
        let a = add(b"A", b"first", None)?;
        let b = add(b"B", b"next", None)?;
        assert_eq!(number_for(&a, Some(COORD))?, Some(1));
        assert_eq!(number_for(&b, Some(COORD))?, Some(2));
        assert_eq!(add(b"A", b"first", None)?, a);
        assert_eq!(add(b"A", b"first", Some(1))?, a);
        drop(add(b"A", b"wrong", None).unwrap_err());
        drop(add(b"B", b"next", Some(1)).unwrap_err());
        drop(number_for(&b, Some("mekanism:Mekanism:other")).unwrap_err());
        assert_eq!(fs::read(root.join(&a))?, b"first");
        assert_eq!(fs::read(root.join(&b).with_file_name(RECEIPT))?, b"B");
        let parent = root.join(coordinate_directory(COORD)?);
        fs::create_dir(parent.join(".pending-killed-writer"))?;
        fs::write(parent.join(".pending-killed-writer/main.jar"), b"partial")?;
        let c = add(b"C", b"third", None)?;
        assert_eq!(number_for(&c, Some(COORD))?, Some(3));
        assert_eq!(fs::read(root.join(c))?, b"third");
        Ok(())
    }

    #[test]
    fn concurrent_coordinate_writers_publish_once() -> Result<()> {
        let root = tempfile::tempdir()?;
        let results = thread::scope(|scope| {
            let writers = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        publish(
                            root.path(),
                            COORD,
                            "main.jar",
                            None,
                            b"A",
                            b"same JAR",
                            &CancellationToken::new(),
                        )
                    })
                })
                .collect::<Vec<_>>();
            writers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect::<Result<Vec<_>>>()
        })?;
        assert!(results.iter().all(|p| p == &results[0]));
        assert_eq!(number_for(&results[0], Some(COORD))?, Some(1));
        Ok(())
    }

    #[test]
    fn nonportable_components_fail_before_cache_creation() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let absent = temp.path().join("absent");
        for coord in [
            "a:../escape:1",
            "a:CON:1",
            "../x:y:1",
            "a:b:1:extra:garbage",
            "a:b:\\bad",
        ] {
            drop(
                publish(
                    &absent,
                    coord,
                    "main.jar",
                    None,
                    b"r",
                    b"j",
                    &CancellationToken::new(),
                )
                .unwrap_err(),
            );
        }
        drop(
            publish(
                &absent,
                COORD,
                "../outside.jar",
                None,
                b"r",
                b"j",
                &CancellationToken::new(),
            )
            .unwrap_err(),
        );
        assert!(!absent.exists());
        Ok(())
    }
}
