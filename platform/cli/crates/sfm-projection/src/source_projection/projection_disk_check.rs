//! Compare generated outputs and detect omitted or stale files in one directory walk.
#[cfg(windows)]
use super::checked_path::is_reparse;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::open_nofollow;
use super::sync::SyncReport;
use super::sync::has_generated_banner;
use crate::cancellation::CancellationToken;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

fn compare_output_bytes<'a>(
    to_verify: &[(PathBuf, &'a str, &[u8])],
    cancel: &CancellationToken,
) -> Result<Vec<(&'a str, bool)>> {
    to_verify
        .par_iter()
        .map_init(
            Vec::new,
            |actual, (absolute, key, expected)| -> Result<(&'a str, bool)> {
                cancel.bail_if_cancelled()?;
                actual.clear();
                let limit = expected.len() as u64 + 1;
                open_nofollow(absolute)?
                    .take(limit)
                    .read_to_end(actual)
                    .wrap_err_with(|| format!("cannot read generated output {key}"))?;
                Ok((*key, actual.as_slice() == *expected))
            },
        )
        .collect()
}

pub(super) struct OutputTree {
    directories: HashSet<String>,
    #[cfg(windows)]
    known_paths: HashSet<String>,
}

impl OutputTree {
    pub(super) fn new(inventory: &CoreFileInventory) -> Self {
        let mut directories = HashSet::new();
        #[cfg(windows)]
        let mut known_paths = HashSet::new();
        for path in inventory
            .paths
            .iter()
            .map(String::as_str)
            .chain(inventory.path_rule_outputs().map(|(p, _)| p))
        {
            #[cfg(windows)]
            known_paths.insert(path.to_ascii_lowercase());
            let mut ancestor = path;
            while let Some((parent, _)) = ancestor.rsplit_once('/') {
                if !directories.insert(parent.to_owned()) {
                    break;
                }
                #[cfg(windows)]
                known_paths.insert(parent.to_ascii_lowercase());
                ancestor = parent;
            }
        }
        Self {
            directories,
            #[cfg(windows)]
            known_paths,
        }
    }

    pub(super) fn check(
        &self,
        root: &Path,
        artifacts: &BTreeMap<String, Cow<'_, [u8]>>,
        omitted: &BTreeSet<String>,
        cancel: &CancellationToken,
    ) -> Result<()> {
        let (report, stale_generated) = self.diff(root, artifacts, omitted, cancel)?;
        let differences = report
            .created
            .into_iter()
            .chain(report.updated)
            .chain(report.removed)
            .chain(stale_generated)
            .collect::<BTreeSet<_>>();
        ensure!(
            differences.is_empty(),
            "{} changed, missing or obsolete outputs: {}",
            differences.len(),
            differences.into_iter().collect::<Vec<_>>().join(", ")
        );
        Ok(())
    }

    pub(super) fn diff(
        &self,
        root: &Path,
        artifacts: &BTreeMap<String, Cow<'_, [u8]>>,
        omitted: &BTreeSet<String>,
        cancel: &CancellationToken,
    ) -> Result<(SyncReport, Vec<String>)> {
        let mut seen = HashSet::with_capacity(artifacts.len());
        let mut report = SyncReport::default();
        let mut stale_generated = Vec::new();
        let mut to_verify: Vec<(PathBuf, &str, &[u8])> = Vec::with_capacity(artifacts.len());
        let mut directories = Vec::new();
        if root.try_exists()? {
            directories.push(root.to_owned());
        }
        while let Some(directory) = directories.pop() {
            for entry in fs::read_dir(&directory)? {
                cancel.bail_if_cancelled()?;
                let entry = entry?;
                let absolute = entry.path();
                let relative = absolute.strip_prefix(root)?;
                let under_src = relative.starts_with("src");
                let java = relative
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("java"));
                let Some(path) = relative.to_str() else {
                    ensure!(!(under_src && java), "catalog Java path is not UTF-8");
                    if under_src && entry.file_type()?.is_dir() {
                        #[cfg(windows)]
                        if is_reparse(&entry.metadata()?) {
                            continue;
                        }
                        directories.push(absolute);
                    }
                    continue;
                };
                #[cfg(windows)]
                let normalized = path.replace('\\', "/");
                #[cfg(windows)]
                let path = normalized.as_str();
                let known_dir = self.directories.contains(path);
                let artifact = artifacts.get_key_value(path);
                let excluded = omitted.contains(path);
                #[cfg(windows)]
                ensure!(
                    known_dir
                        || artifact.is_some()
                        || excluded
                        || !self.known_paths.contains(&path.to_ascii_lowercase()),
                    "generated output has a different case than its authored path: {path}"
                );
                let kind = entry.file_type()?;
                // Windows supplies no-follow attributes in the same directory enumeration.
                #[cfg(windows)]
                let metadata = entry.metadata()?;
                #[cfg(windows)]
                let reparse = is_reparse(&metadata);
                #[cfg(not(windows))]
                let reparse = kind.is_symlink();
                if known_dir {
                    ensure!(
                        kind.is_dir() && !reparse,
                        "generated output traverses a symlink, reparse point or non-directory: {path}"
                    );
                    directories.push(absolute);
                } else if let Some((key, expected)) = artifact {
                    ensure!(
                        kind.is_file() && !reparse,
                        "source projection path is not a regular non-reparse file: {path}"
                    );
                    seen.insert(key.as_str());
                    #[cfg(windows)]
                    if metadata.len() != expected.len() as u64 {
                        report.updated.push(key.clone());
                        continue;
                    }
                    to_verify.push((absolute, key.as_str(), expected.as_ref()));
                } else if excluded {
                    ensure!(
                        kind.is_file() && !reparse,
                        "omitted output '{path}' is not a regular file"
                    );
                    report.removed.push(path.to_owned());
                } else if under_src && !reparse {
                    if kind.is_dir() {
                        directories.push(absolute);
                    } else if kind.is_file() && java && has_generated_banner(&absolute)? {
                        stale_generated.push(path.to_owned());
                    }
                }
            }
        }
        for (key, matches) in compare_output_bytes(&to_verify, cancel)? {
            if matches {
                report.unchanged.push(key.to_owned());
            } else {
                report.updated.push(key.to_owned());
            }
        }
        finalize_diff(&mut report, &mut stale_generated, artifacts, &seen);
        Ok((report, stale_generated))
    }
}

fn finalize_diff(
    report: &mut SyncReport,
    stale_generated: &mut [String],
    artifacts: &BTreeMap<String, Cow<'_, [u8]>>,
    seen: &HashSet<&str>,
) {
    report.created.extend(
        artifacts
            .keys()
            .filter(|path| !seen.contains(path.as_str()))
            .cloned(),
    );
    report.created.sort();
    report.updated.sort();
    report.removed.sort();
    report.unchanged.sort();
    stale_generated.sort();
}

#[cfg(test)]
mod tests {
    use super::super::inputs::GENERATED_BANNER;
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn detects_nested_stale_java_and_omitted_directories_without_visiting_builds() -> Result<()> {
        let temp = tempdir()?;
        let root = temp.path();
        let omitted = String::from("resources/removed.json");
        let tree = OutputTree::new(&CoreFileInventory::from_paths([omitted.clone()]));
        let artifacts = BTreeMap::new();
        let omitted = BTreeSet::from([omitted]);
        let check = || tree.check(root, &artifacts, &omitted, &CancellationToken::new());
        fs::create_dir_all(root.join("build/generated"))?;
        fs::write(root.join("build/generated/Ignore.java"), GENERATED_BANNER)?;
        fs::create_dir_all(root.join("src/new/nested"))?;
        fs::write(root.join("src/new/nested/Mine.java"), "class Mine {}")?;
        check()?;

        let stale = root.join("src/new/nested/Stale.JAVA");
        fs::write(
            &stale,
            format!("\u{feff}{GENERATED_BANNER}\nclass Stale {{}}"),
        )?;
        assert!(
            check()
                .unwrap_err()
                .to_string()
                .contains("src/new/nested/Stale.JAVA")
        );
        fs::remove_file(stale)?;
        let excluded = root.join("resources/removed.json");
        fs::create_dir_all(&excluded)?;
        assert!(
            check()
                .unwrap_err()
                .to_string()
                .contains("not a regular file")
        );
        fs::remove_dir(&excluded)?;
        fs::write(&excluded, "")?;
        assert!(
            check()
                .unwrap_err()
                .to_string()
                .contains("resources/removed.json")
        );
        Ok(())
    }

    #[test]
    fn directory_symlink_cannot_supply_a_selected_or_omitted_output() -> Result<()> {
        use std::os::windows::fs::symlink_dir;
        let temp = tempdir()?;
        let root = temp.path().join("root");
        let external = temp.path().join("external");
        fs::create_dir(&root)?;
        fs::create_dir(&external)?;
        #[cfg(windows)]
        if let Err(error) = symlink_dir(&external, root.join("src")) {
            if error.raw_os_error() == Some(1314) {
                return Ok(());
            }
            return Err(error.into());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&external, root.join("src"))?;
        let omitted = String::from("src/Hidden.java");
        let tree = OutputTree::new(&CoreFileInventory::from_paths([omitted.clone()]));
        let error = tree
            .check(
                &root,
                &BTreeMap::new(),
                &BTreeSet::from([omitted]),
                &CancellationToken::new(),
            )
            .unwrap_err();
        assert!(error.to_string().contains("reparse point"));
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    fn case_alias_of_an_omitted_file_is_reported() -> Result<()> {
        let temp = tempdir()?;
        let omitted = String::from("resources/omitted.json");
        let tree = OutputTree::new(&CoreFileInventory::from_paths([omitted.clone()]));
        fs::create_dir(temp.path().join("resources"))?;
        fs::write(temp.path().join("resources/OMITTED.json"), "")?;
        let error = tree
            .check(
                temp.path(),
                &BTreeMap::new(),
                &BTreeSet::from([omitted]),
                &CancellationToken::new(),
            )
            .unwrap_err();
        assert!(error.to_string().contains("different case"));
        Ok(())
    }
}
