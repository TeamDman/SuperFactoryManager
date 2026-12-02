use super::super::build_execution::execution_context::ExecutionContext;
use super::held_launch_inputs::capture_mutable_launch_input;
use std::cmp::Reverse;
use std::collections::BTreeMap;
#[cfg(windows)]
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::path::Prefix;

fn launch_path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

// These are textual representations of one admitted path, not filesystem aliases.
fn launch_path_spellings(path: &Path) -> Vec<String> {
    let text = launch_path_text(path);
    let mut spellings = vec![text.clone()];
    #[cfg(windows)]
    {
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            match prefix.kind() {
                Prefix::Disk(_) => spellings.push(format!("//?/{text}")),
                Prefix::VerbatimDisk(_) => {
                    if let Some(normal) = text.strip_prefix("//?/") {
                        spellings.push(normal.to_owned());
                    }
                }
                Prefix::UNC(_, _) => spellings.push(format!("//?/UNC/{}", &text[2..])),
                Prefix::VerbatimUNC(_, _) => {
                    if let Some(normal) = text.strip_prefix("//?/UNC/") {
                        spellings.push(format!("//{normal}"));
                    }
                }
                _ => {}
            }
        }
    }
    spellings.sort_by_key(|spelling| Reverse(spelling.len()));
    spellings.dedup();
    spellings
}

pub(in crate::jar_build::engine) fn launch_authority_matches(source: &Path, matched: &str) -> bool {
    #[cfg(windows)]
    {
        if let Some(Component::Prefix(prefix)) = source.components().next()
            && let Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) = prefix.kind()
        {
            let candidate = PathBuf::from(matched.replace('/', "\\"));
            return match candidate.components().next() {
                Some(Component::Prefix(prefix)) => match prefix.kind() {
                    Prefix::UNC(actual_server, actual_share)
                    | Prefix::VerbatimUNC(actual_server, actual_share) => {
                        server == actual_server && share == actual_share
                    }
                    _ => false,
                },
                _ => false,
            };
        }
    }
    let _ = (source, matched);
    true
}

pub(in crate::jar_build::engine) fn rewrite_captured_launch_value(
    value: &str,
    captured: &BTreeMap<PathBuf, PathBuf>,
) -> String {
    let mut pairs = captured.iter().collect::<Vec<_>>();
    pairs.sort_by_key(|(source, _)| Reverse(source.as_os_str().len()));
    pairs
        .into_iter()
        .fold(value.to_owned(), |value, (source, target)| {
            replace_launch_path(&value, source, target)
        })
}

fn launch_path_delimiter(character: char) -> bool {
    character.is_whitespace() || ";:,!=\"'[]".contains(character)
}

fn launch_path_matches(
    value: &str,
    source: &Path,
    descendants: bool,
    leading_delimiter: bool,
) -> Vec<(usize, usize)> {
    let portable = value.replace('\\', "/");
    let searchable = if cfg!(windows) {
        portable.to_ascii_lowercase()
    } else {
        portable
    };
    let mut matches = Vec::new();
    for spelling in launch_path_spellings(source) {
        let needle = if cfg!(windows) {
            spelling.to_ascii_lowercase()
        } else {
            spelling
        };
        for (start, _) in searchable.match_indices(&needle) {
            let end = start + needle.len();
            let before = value[..start].chars().next_back();
            let after = value[end..].chars().next();
            if (!leading_delimiter || before.is_none_or(launch_path_delimiter))
                && (after.is_none_or(launch_path_delimiter)
                    || (descendants
                        && after.is_some_and(|character| matches!(character, '/' | '\\'))))
            {
                matches.push((start, end));
            }
        }
    }
    matches.sort_unstable_by_key(|(start, end)| (*start, Reverse(*end)));
    matches.dedup();
    matches
}

pub(in crate::jar_build::engine) fn replace_launch_path(
    value: &str,
    source: &Path,
    target: &Path,
) -> String {
    let mut output = String::with_capacity(value.len());
    let mut consumed = 0;
    for (start, end) in launch_path_matches(value, source, source.is_dir(), true) {
        if start < consumed || !launch_authority_matches(source, &value[start..end]) {
            continue;
        }
        output.push_str(&value[consumed..start]);
        output.push_str(&target.to_string_lossy());
        consumed = end;
    }
    output.push_str(&value[consumed..]);
    output
}

fn matches_exempt_launch_root(value: &str, start: usize, exempt_roots: &[PathBuf]) -> bool {
    if exempt_roots.is_empty() {
        return false;
    }
    let before_ok = value[..start]
        .chars()
        .next_back()
        .is_none_or(launch_path_delimiter)
        || value[..start].ends_with("%%");
    if !before_ok {
        return false;
    }
    let portable = value[start..].replace('\\', "/");
    let searchable = if cfg!(windows) {
        portable.to_ascii_lowercase()
    } else {
        portable
    };
    for root in exempt_roots {
        for spelling in launch_path_spellings(root) {
            let needle = if cfg!(windows) {
                spelling.to_ascii_lowercase()
            } else {
                spelling
            };
            if searchable.starts_with(&needle) {
                let end = start + needle.len();
                let after_ok = value[end..]
                    .chars()
                    .next()
                    .is_none_or(launch_path_delimiter);
                if after_ok && launch_authority_matches(root, &value[start..end]) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(all(test, windows))]
pub(in crate::jar_build::engine) fn cache_path_in_launch_value(
    value: &str,
    cache: &Path,
) -> eyre::Result<Option<PathBuf>> {
    cache_path_in_launch_value_with_exemptions(value, cache, &[])
}

fn cache_path_in_launch_value_with_exemptions(
    value: &str,
    cache: &Path,
    exempt_roots: &[PathBuf],
) -> eyre::Result<Option<PathBuf>> {
    eyre::ensure!(
        value.len() <= 1024 * 1024,
        "launch argument/environment value exceeds limit"
    );
    let Some((start, root_end)) = launch_path_matches(value, cache, true, false)
        .into_iter()
        .find(|(start, _)| !matches_exempt_launch_root(value, *start, exempt_roots))
    else {
        return Ok(None);
    };
    eyre::ensure!(
        value[..start]
            .chars()
            .next_back()
            .is_none_or(launch_path_delimiter),
        "mutable launch cache path has unsupported token boundary"
    );
    eyre::ensure!(
        launch_authority_matches(cache, &value[start..root_end]),
        "mutable launch cache authority spelling differs from owner"
    );
    let portable = value.replace('\\', "/");
    let tail = &portable[start..];
    let mut ends = tail
        .char_indices()
        .filter_map(|(offset, character)| {
            (offset >= root_end - start
                && (character.is_whitespace() || ";:,!=\"'".contains(character)))
            .then_some(offset)
        })
        .collect::<Vec<_>>();
    ends.push(tail.len());
    for end in ends.into_iter().rev() {
        let spelling = &tail[..end];
        let path = if cfg!(windows) {
            PathBuf::from(spelling.replace('/', "\\"))
        } else {
            PathBuf::from(spelling)
        };
        if path.exists() {
            return Ok(Some(path));
        }
    }
    eyre::bail!("unresolved mutable cache path in launch argument/environment: {value}");
}

#[cfg(all(test, windows))]
pub(in crate::jar_build::engine) fn rewrite_owned_launch_values(
    context: &ExecutionContext<'_>,
    session: &Path,
    args: &mut [String],
    env: &mut BTreeMap<String, String>,
    captured: &mut BTreeMap<PathBuf, PathBuf>,
    budget: &mut (usize, u64),
) -> eyre::Result<()> {
    rewrite_owned_launch_values_with_shared_roots(
        context,
        session,
        args,
        env,
        captured,
        budget,
        &[],
    )
}

pub(in crate::jar_build::engine) fn rewrite_owned_launch_values_with_shared_roots(
    context: &ExecutionContext<'_>,
    session: &Path,
    args: &mut [String],
    env: &mut BTreeMap<String, String>,
    captured: &mut BTreeMap<PathBuf, PathBuf>,
    budget: &mut (usize, u64),
    held_shared_roots: &[PathBuf],
) -> eyre::Result<()> {
    let cache = dunce::canonicalize(&context.plan.cache_dir)?;
    for value in args.iter_mut().chain(env.values_mut()) {
        *value = rewrite_captured_launch_value(value, captured);
        // Also admit path-valued properties, native-library directories and agents
        // supplied by the loader config, not only the explicit classpath vectors.
        for _ in 0..4096 {
            let Some(input) =
                cache_path_in_launch_value_with_exemptions(value, &cache, held_shared_roots)?
            else {
                break;
            };
            capture_mutable_launch_input(context, session, &input, captured, false, budget)?;
            let rewritten = rewrite_captured_launch_value(value, captured);
            eyre::ensure!(
                rewritten != *value,
                "cannot rewrite mutable launch input spelling"
            );
            *value = rewritten;
        }
        eyre::ensure!(
            cache_path_in_launch_value_with_exemptions(value, &cache, held_shared_roots)?.is_none(),
            "unowned mutable cache input remains in launch argument/environment"
        );
    }
    Ok(())
}
