use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::fs::read;
use std::io::Write as _;
use std::path::Path;

#[derive(Debug)]
pub(super) enum ReplaceExistingError {
    ConcurrentModification,
    Io(String),
}

impl ReplaceExistingError {
    pub(super) const fn code(&self) -> &'static str {
        match self {
            Self::ConcurrentModification => "refresh.concurrent-modification",
            Self::Io(_) => "refresh.atomic-replace-failed",
        }
    }
}

impl Display for ReplaceExistingError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::ConcurrentModification => f.write_str(
                "release-review document changed while refresh was running; no refreshed bytes were published",
            ),
            Self::Io(message) => f.write_str(message),
        }
    }
}

pub(super) fn write_existing_atomically_if_unchanged(
    path: &Path,
    expected: &[u8],
    output: &[u8],
) -> Result<(), ReplaceExistingError> {
    let parent = path.parent().ok_or_else(|| {
        ReplaceExistingError::Io(format!(
            "release-review document has no parent: {}",
            path.display()
        ))
    })?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".sfm-release-review-refresh-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|error| {
            ReplaceExistingError::Io(format!(
                "could not prepare atomic refresh beside {}: {error}",
                path.display()
            ))
        })?;
    temporary.write_all(output).map_err(|error| {
        ReplaceExistingError::Io(format!(
            "could not stage refreshed release-review document {}: {error}",
            path.display()
        ))
    })?;
    temporary.as_file_mut().sync_all().map_err(|error| {
        ReplaceExistingError::Io(format!(
            "could not flush refreshed release-review document {}: {error}",
            path.display()
        ))
    })?;
    let current = read(path).map_err(|error| {
        ReplaceExistingError::Io(format!(
            "could not re-read release-review document {} before replacement: {error}",
            path.display()
        ))
    })?;
    if current != expected {
        return Err(ReplaceExistingError::ConcurrentModification);
    }
    temporary.persist(path).map_err(|error| {
        ReplaceExistingError::Io(format!(
            "could not atomically replace release-review document {}: {}",
            path.display(),
            error.error
        ))
    })?;
    Ok(())
}
