use crate::source_projection::projection_name::ProjectionName;
use crate::source_projection::sync::MANIFEST_FILE;
use eyre::Result;
use eyre::ensure;
use std::collections::HashSet;

///
/// # Errors
/// Rejects invalid paths or paths outside the allowed output surface.
pub fn validate_output_path(path: &str) -> Result<()> {
    ProjectionName::validate(path)?;
    ensure!(
        !path.split('/').any(|part| [".git", ".gradle", ".idea"]
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name)))
            && !path
                .split('/')
                .next()
                .is_some_and(|part| ["build", "run", "target"]
                    .iter()
                    .any(|name| part.eq_ignore_ascii_case(name)))
            && !path
                .split('/')
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case(MANIFEST_FILE)),
        "core output `{path}` names generated state or projection provenance"
    );
    Ok(())
}

pub(super) fn validate_path_collisions<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    role: &str,
) -> Result<()> {
    let mut files = Vec::new();
    for path in paths {
        ProjectionName::validate(path)?;
        let folded = path.to_ascii_lowercase();
        files.push((folded, path));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    for pair in files.windows(2) {
        let (folded, path) = &pair[1];
        let (before, other) = &pair[0];
        if folded == before {
            ensure!(
                other == path,
                "{role} paths `{other}` and `{path}` collide by case"
            );
        }
    }
    files.dedup_by(|a, b| a.0 == b.0);
    // A folded directory-prefix group is contiguous in this sorted vector.
    // Adjacent members therefore prove consistent component spelling without
    // allocating a folded String for every repeated ancestor of every file.
    let mut previous: Option<(&str, &str)> = None;
    for (folded, path) in &files {
        if let Some((before, original)) = previous {
            let shared = folded
                .bytes()
                .zip(before.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            for (index, _) in folded
                .match_indices('/')
                .take_while(|(index, _)| *index < shared)
            {
                let prefix = &path[..index];
                let other = &original[..index];
                ensure!(
                    other == prefix,
                    "{role} path components `{other}` and `{prefix}` collide by case"
                );
            }
        }
        previous = Some((folded, path));
    }
    let file_names = files
        .iter()
        .map(|(folded, _)| folded.as_str())
        .collect::<HashSet<_>>();
    for (folded, path) in &files {
        for (index, _) in folded.match_indices('/') {
            ensure!(
                !file_names.contains(&folded[..index]),
                "{role} file `{path}` conflicts with an ancestor file"
            );
        }
    }
    Ok(())
}
