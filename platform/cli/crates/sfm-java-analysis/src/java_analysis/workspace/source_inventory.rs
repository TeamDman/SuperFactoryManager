use super::super::JavaSourceRootKind;
use super::super::JavaSourceRootOutput;
use super::super::is_excluded_java_source;
use super::java_source_file::JavaSourceFile;
use super::source_paths::path_relative;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::mem::take;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn collect_files(
    root: &Path,
    report_base: &Path,
    root_id: &str,
    source_set: &str,
    excludes: &[String],
    output: &mut Vec<JavaSourceFile>,
) -> eyre::Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.wrap_err_with(|| format!("Failed to walk {}", root.display()))?;
        if !entry.file_type().is_file()
            || entry.path().extension().and_then(|value| value.to_str()) != Some("java")
        {
            continue;
        }
        let relative_to_root = path_relative(root, entry.path())?;
        if is_excluded_java_source(&relative_to_root, excludes) {
            continue;
        }
        output.push(JavaSourceFile {
            absolute_path: entry.path().to_path_buf(),
            root_id: root_id.to_owned(),
            root_relative_path: relative_to_root,
            report_path: path_relative(report_base, entry.path())?,
            source_set: source_set.to_owned(),
            source_override: None,
        });
    }
    Ok(())
}

pub(super) fn collect_files_with_prefix(
    root: &Path,
    report_prefix: &str,
    root_id: &str,
    source_set: &str,
    excludes: &[String],
    output: &mut Vec<JavaSourceFile>,
) -> eyre::Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.wrap_err_with(|| format!("Failed to walk {}", root.display()))?;
        if !entry.file_type().is_file()
            || entry.path().extension().and_then(|value| value.to_str()) != Some("java")
        {
            continue;
        }
        let relative = path_relative(root, entry.path())?;
        if is_excluded_java_source(&relative, excludes) {
            continue;
        }
        output.push(JavaSourceFile {
            absolute_path: entry.path().to_path_buf(),
            root_id: root_id.to_owned(),
            root_relative_path: relative.clone(),
            report_path: format!("{}/{relative}", report_prefix.trim_end_matches('/')),
            source_set: source_set.to_owned(),
            source_override: None,
        });
    }
    Ok(())
}

pub(super) fn deduplicate_files(files: &mut Vec<JavaSourceFile>) -> eyre::Result<()> {
    let mut unique = BTreeMap::<PathBuf, JavaSourceFile>::new();
    for file in take(files) {
        match unique.get_mut(&file.absolute_path) {
            Some(existing) if existing.source_set != file.source_set => {
                eyre::bail!(
                    "Java source {} was assigned to conflicting source sets `{}` and `{}`",
                    file.absolute_path.display(),
                    existing.source_set,
                    file.source_set
                );
            }
            Some(existing) if file.report_path < existing.report_path => *existing = file,
            Some(_) => {}
            None => {
                unique.insert(file.absolute_path.clone(), file);
            }
        }
    }
    files.extend(unique.into_values());
    files.sort_by(|left, right| {
        left.report_path
            .cmp(&right.report_path)
            .then(left.source_set.cmp(&right.source_set))
    });
    Ok(())
}

pub(super) fn root_output(
    id: String,
    source_set: &str,
    path: String,
    kind: JavaSourceRootKind,
    exists: bool,
) -> JavaSourceRootOutput {
    JavaSourceRootOutput {
        id,
        source_set: source_set.to_owned(),
        path,
        kind,
        exists,
    }
}
