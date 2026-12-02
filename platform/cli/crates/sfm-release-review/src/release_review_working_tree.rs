//! Commit-before / captured-files-after source adapter. No Git writes or live comment targets.

use crate::cancellation::CancellationToken;
use crate::release_review_capture::WorkingTreeCaptureV1;
use crate::release_review_capture::WorkingTreeEntryV1;
use crate::release_review_capture::{self};
use crate::release_review_capture_io::CaptureBudget;
use crate::release_review_capture_io::DiskFile;
use crate::release_review_capture_io::FILE_LIMIT;
use crate::release_review_capture_io::TEXT_LIMIT;
use crate::release_review_capture_io::TOTAL_LIMIT;
use crate::release_review_capture_io::read_disk;
use crate::review_session_v1::sha256;
use eyre::Context as _;
use eyre::eyre;
use gix::bstr::BString;
use gix::dir::EntryRef;
use gix::dir::entry::Status;
use gix::dir::walk::Action;
use gix::dir::walk::Delegate;
use gix::dir::walk::EmissionMode;
use gix::hash::Kind;
use gix::hash::ObjectId;
use gix::index::File;
use gix::index::State;
use gix::index::entry::Stage;
use gix::objs;
use gix::objs::tree::EntryMode;
use gix::open;
use sha1::Digest as _;
use sha1::Sha1;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::btree_map::Entry;
use std::ops::ControlFlow;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

const PATH_LIMIT: usize = 100_000;
const LIST_LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct WorkingTreeReviewConfig {
    pub repository_root: PathBuf,
    pub lane_id: String,
    pub repository_id: String,
    pub before: String,
    pub scope_paths: Vec<String>,
    pub excluded_paths: Vec<String>,
    pub include_untracked: bool,
    pub review_evidence_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GitEntry {
    pub mode: String,
    pub object: String,
}

impl GitEntry {
    fn regular(&self) -> bool {
        matches!(self.mode.as_str(), "100644" | "100755")
    }
}

#[derive(Debug)]
pub struct WorkingTreeReviewInputs {
    pub capture: WorkingTreeCaptureV1,
    pub before_commit: String,
    pub before_tree: String,
    pub(crate) before_entries: BTreeMap<String, GitEntry>,
    pub(crate) before_bytes: BTreeMap<String, Vec<u8>>,
    pub(crate) after_text: BTreeMap<String, String>,
}

struct Observation {
    head: String,
    tree: String,
    index: BTreeMap<String, GitEntry>,
    entries: Vec<WorkingTreeEntryV1>,
    exclusions: Vec<String>,
    texts: BTreeMap<String, String>,
    bytes_read: u64,
}

/// Read two agreeing observations, then immutable before objects. The returned
/// evidence is detached from the checkout and can be materialized without IO.
///
/// # Errors
/// Refuses unsafe paths, conflicts, races, missing authority, cancellation and resource limits.
pub fn capture(
    config: &WorkingTreeReviewConfig,
    cancellation: &CancellationToken,
) -> eyre::Result<WorkingTreeReviewInputs> {
    capture_with_between_passes(config, cancellation, || {})
}

fn capture_with_between_passes(
    config: &WorkingTreeReviewConfig,
    cancellation: &CancellationToken,
    between_passes: impl FnOnce(),
) -> eyre::Result<WorkingTreeReviewInputs> {
    let budget = CaptureBudget::new(cancellation);
    capture_observed(config, &budget, between_passes, true)
}

/// Compare only the declared capture scope to disk; changes outside it are irrelevant.
///
/// # Errors
/// Returns unavailable on unsafe source state, conflicting edits, cancellation or deadline.
pub fn scope_matches(
    config: &WorkingTreeReviewConfig,
    saved: &WorkingTreeCaptureV1,
    cancellation: &CancellationToken,
) -> eyre::Result<(bool, String)> {
    saved.validate()?;
    let budget = CaptureBudget::with_timeout(cancellation, Duration::from_secs(20));
    let mut now = capture_observed(config, &budget, || {}, false)?.capture;
    // Commit identity is reported independently. Derived document IDs and clocks
    // are not part of the content projection; the original baseline still is.
    let head = now.observed_head_commit.clone();
    now.observed_head_commit
        .clone_from(&saved.observed_head_commit);
    now.observed_head_tree.clone_from(&saved.observed_head_tree);
    Ok((now.computed_id() == saved.id, head))
}

#[expect(
    clippy::too_many_lines,
    reason = "keep the two-pass observation and publication preconditions in one auditable sequence"
)]
fn capture_observed(
    config: &WorkingTreeReviewConfig,
    budget: &CaptureBudget,
    between_passes: impl FnOnce(),
    include_before_bytes: bool,
) -> eyre::Result<WorkingTreeReviewInputs> {
    let root =
        dunce::canonicalize(&config.repository_root).wrap_err("resolve capture repository")?;
    budget.check()?;
    let repo = capture_repository(&root)?;
    let git_root = repo
        .workdir()
        .ok_or_else(|| eyre!("working tree required"))?;
    if dunce::canonicalize(git_root)? != root {
        return Err(eyre!("capture root must be the Git top-level"));
    }
    if config.lane_id.trim().is_empty() || config.repository_id.trim().is_empty() {
        return Err(eyre!("capture lane/repository must not be blank"));
    }
    let scopes = canonical_prefixes(config.scope_paths.clone())?;
    if scopes.is_empty() {
        return Err(eyre!("working-tree capture requires an explicit --scope"));
    }
    release_review_capture::validate_path(&config.review_evidence_path, false)?;
    let mut exclusions = config.excluded_paths.clone();
    exclusions.push(config.review_evidence_path.clone());
    let exclusions = canonical_prefixes(exclusions)?;
    let before_commit = resolve(budget, &repo, &config.before, "commit")?;
    let before_tree = resolve(budget, &repo, &before_commit, "tree")?;
    let before_entries = tree_entries(budget, &repo, &before_tree, &scopes)?;
    let first = observe(
        budget,
        &repo,
        &scopes,
        &exclusions,
        config.include_untracked,
        &before_entries,
    )?;
    between_passes();
    let second = observe(
        budget,
        &repo,
        &scopes,
        &exclusions,
        config.include_untracked,
        &before_entries,
    )?;
    if first.head != second.head
        || first.tree != second.tree
        || first.index != second.index
        || first.entries != second.entries
        || first.exclusions != second.exclusions
    {
        return Err(eyre!(
            "working-tree changed between capture passes; no review was created"
        ));
    }
    let mut manifest = WorkingTreeCaptureV1 {
        schema: release_review_capture::SCHEMA.into(),
        id: String::new(),
        observed_head_commit: second.head,
        observed_head_tree: second.tree,
        captured_at_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis()
            .try_into()?,
        consistency: "verified_two_pass".into(),
        scope_paths: scopes,
        excluded_paths: second.exclusions,
        include_untracked: config.include_untracked,
        entries: second.entries,
    };
    manifest.id = manifest.computed_id();
    for entry in &mut manifest.entries {
        if entry.materialization == "utf8" {
            entry.document_revision_id = Some(document_id(
                config,
                &manifest.id,
                "after",
                &entry.path,
                entry
                    .sha256
                    .as_deref()
                    .ok_or_else(|| eyre!("UTF-8 capture entry has no hash: {}", entry.path))?,
            ));
        }
    }
    manifest.validate()?;
    // Only changed paths need embedded before bytes; unchanged files remain hash-only scope evidence.
    let changed = manifest
        .entries
        .iter()
        .filter(|e| e.materialization != "unchanged")
        .filter_map(|entry| {
            before_entries
                .get(&entry.path)
                .filter(|old| old.regular())
                .map(|old| (entry.path.clone(), old.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    let before_bytes = if include_before_bytes {
        read_blobs(
            budget,
            &repo,
            &changed,
            first.bytes_read.max(second.bytes_read),
        )?
    } else {
        BTreeMap::new()
    };
    budget.check()?;
    Ok(WorkingTreeReviewInputs {
        capture: manifest,
        before_commit,
        before_tree,
        before_entries,
        before_bytes,
        after_text: second.texts,
    })
}

pub(crate) fn document_id(
    config: &WorkingTreeReviewConfig,
    source: &str,
    side: &str,
    path: &str,
    hash: &str,
) -> String {
    let digest = sha256(
        format!(
            "{}\0{}\0{source}\0{side}\0{path}\0{hash}",
            config.repository_id, config.lane_id
        )
        .as_bytes(),
    );
    format!("review-document:sha256:{digest}")
}

fn capture_repository(root: &Path) -> eyre::Result<gix::Repository> {
    let mut repo = gix::open_opts(
        root,
        open::Options::isolated().config_overrides(["gitoxide.objects.allocLimit=67108864"]),
    )?;
    repo.objects.ignore_replacements = true;
    Ok(repo)
}

fn resolve(
    budget: &CaptureBudget,
    repo: &gix::Repository,
    revision: &str,
    kind: &str,
) -> eyre::Result<String> {
    budget.check()?;
    let target = match kind {
        "commit" => objs::Kind::Commit,
        "tree" => objs::Kind::Tree,
        _ => return Err(eyre!("unsupported capture revision kind: {kind}")),
    };
    let id = repo
        .rev_parse_single(revision.as_bytes())?
        .object()?
        .peel_to_kind(target)?
        .id;
    eyre::ensure!(
        id.kind() == Kind::Sha1,
        "capture requires a SHA-1 Git {kind}"
    );
    budget.check()?;
    Ok(id.to_string())
}

fn tree_entries(
    budget: &CaptureBudget,
    repo: &gix::Repository,
    tree_id: &str,
    scopes: &[String],
) -> eyre::Result<BTreeMap<String, GitEntry>> {
    let tree = repo.find_tree(ObjectId::from_hex(tree_id.as_bytes())?)?;
    let mut pending = Vec::new();
    let mut entries = BTreeMap::new();
    let mut size = 0;
    let mut record = |path: String, mode: EntryMode, id: ObjectId| -> eyre::Result<()> {
        release_review_capture::validate_path(&path, false)?;
        size += path.len() as u64 + 55;
        eyre::ensure!(
            size <= LIST_LIMIT && entries.len() < PATH_LIMIT,
            "capture Git tree listing exceeds limit"
        );
        entries.insert(
            path,
            GitEntry {
                mode: format!("{:06o}", mode.value()),
                object: id.to_string(),
            },
        );
        Ok(())
    };
    for scope in scopes {
        budget.check()?;
        if scope == "." {
            pending.push((String::new(), tree.id));
        } else if let Some(entry) = tree.lookup_entry_by_path(scope)? {
            if entry.mode().is_tree() {
                pending.push((scope.clone(), entry.object_id()));
            } else {
                record(scope.clone(), entry.mode(), entry.object_id())?;
            }
        }
    }
    while let Some((prefix, id)) = pending.pop() {
        for entry in repo.find_tree(id)?.iter() {
            budget.check()?;
            let entry = entry?;
            let name = from_utf8(entry.filename())
                .wrap_err("capture cannot represent non-UTF-8 Git paths")?;
            let path = if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}/{name}")
            };
            if entry.mode().is_tree() {
                release_review_capture::validate_path(&path, false)?;
                eyre::ensure!(
                    pending.len() < PATH_LIMIT,
                    "capture exceeds directory limit"
                );
                pending.push((path, entry.object_id()));
            } else {
                record(path, entry.mode(), entry.object_id())?;
            }
        }
    }
    Ok(entries)
}

struct IndexObservation {
    entries: BTreeMap<String, GitEntry>,
    untracked: BTreeSet<String>,
}

fn read_index(
    repo: &gix::Repository,
    budget: &CaptureBudget,
    scopes: &[String],
    include_untracked: bool,
) -> eyre::Result<IndexObservation> {
    budget.check()?;
    // Each pass needs an independent observation, even for a replaced index with the same mtime.
    let index = if repo.index_path().try_exists()? {
        repo.open_index()?
    } else {
        File::from_state(State::new(repo.object_hash()), repo.index_path())
    };
    let prefixes: BTreeSet<&[u8]> = scopes.iter().map(String::as_bytes).collect();
    let mut entries = BTreeMap::new();
    let mut path_bytes = 0usize;
    for entry in index.entries() {
        budget.check()?;
        let path: &[u8] = entry.path(&index);
        if !prefixes.contains(&b"."[..])
            && !prefixes.contains(path)
            && !path
                .iter()
                .enumerate()
                .any(|(i, ch)| *ch == b'/' && prefixes.contains(&path[..i]))
        {
            continue;
        }
        let path = from_utf8(path).wrap_err("capture cannot represent non-UTF-8 Git paths")?;
        release_review_capture::validate_path(path, false)?;
        eyre::ensure!(
            entry.stage() == Stage::Unconflicted,
            "working-tree capture refuses unmerged/conflicted index entries"
        );
        let mode = format!("{:06o}", entry.mode.bits());
        let object = entry.id.to_string();
        path_bytes += path.len() + 60;
        eyre::ensure!(
            entries.len() < PATH_LIMIT && path_bytes as u64 <= LIST_LIMIT,
            "capture Git index listing exceeds limit"
        );
        eyre::ensure!(
            entries
                .insert(path.to_owned(), GitEntry { mode, object })
                .is_none(),
            "duplicate Git index path"
        );
    }
    let untracked = if include_untracked {
        untracked_paths(repo, &index, budget, scopes)?
    } else {
        BTreeSet::new()
    };
    Ok(IndexObservation { entries, untracked })
}

fn untracked_paths(
    repo: &gix::Repository,
    index: &State,
    budget: &CaptureBudget,
    scopes: &[String],
) -> eyre::Result<BTreeSet<String>> {
    struct Paths {
        entries: BTreeSet<String>,
        size: usize,
        error: Option<eyre::Report>,
    }
    impl Delegate for Paths {
        fn emit(&mut self, entry: EntryRef<'_>, _: Option<Status>) -> Action {
            if entry.status == Status::Untracked {
                let result = (|| -> eyre::Result<()> {
                    self.size += entry.rela_path.len() + 1;
                    eyre::ensure!(
                        self.entries.len() < PATH_LIMIT && self.size as u64 <= LIST_LIMIT,
                        "capture untracked listing exceeds limit"
                    );
                    let path = from_utf8(&entry.rela_path)
                        .wrap_err("capture cannot represent non-UTF-8 Git paths")?;
                    release_review_capture::validate_path(path, false)?;
                    self.entries.insert(path.to_owned());
                    Ok(())
                })();
                if let Err(error) = result {
                    self.error = Some(error);
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        }
    }
    let mut paths = Paths {
        entries: BTreeSet::new(),
        size: 0,
        error: None,
    };
    let patterns = scopes
        .iter()
        .filter(|p| p.as_str() != ".")
        .map(|p| BString::from(format!(":(top,literal){p}")));
    let options = repo
        .dirwalk_options()?
        .empty_patterns_match_prefix(false)
        .emit_untracked(EmissionMode::Matching);
    budget.interruptible(|interrupt| {
        repo.dirwalk(index, patterns, interrupt, options, &mut paths)?;
        Ok(())
    })?;
    if let Some(error) = paths.error {
        return Err(error);
    }
    Ok(paths.entries)
}

#[expect(
    clippy::too_many_lines,
    reason = "one bounded enumeration and per-path evidence pass keeps authority checks adjacent to disk reads"
)]
fn observe(
    budget: &CaptureBudget,
    repo: &gix::Repository,
    scopes: &[String],
    exclusions: &[String],
    untracked: bool,
    before: &BTreeMap<String, GitEntry>,
) -> eyre::Result<Observation> {
    let root = repo
        .workdir()
        .ok_or_else(|| eyre!("working tree required"))?;
    let head = resolve(budget, repo, "HEAD", "commit")?;
    let tree = resolve(budget, repo, &head, "tree")?;
    let IndexObservation {
        entries: index,
        untracked: others,
    } = read_index(repo, budget, scopes, untracked)?;
    let mut paths = before
        .keys()
        .chain(index.keys())
        .cloned()
        .collect::<BTreeSet<_>>();
    paths.extend(others.iter().cloned());
    if paths.len() > PATH_LIMIT {
        return Err(eyre!("capture exceeds {PATH_LIMIT} combined paths"));
    }
    let mut exclusions = exclusions.to_vec();
    for path in &paths {
        if !index.contains_key(path) && !before.contains_key(path) && sensitive_untracked_name(path)
        {
            exclusions.push(path.clone());
        }
    }
    let exclusions = canonical_prefixes(exclusions)?;
    let scope_set = scopes.iter().map(String::as_str).collect::<BTreeSet<_>>();
    let excluded_set = exclusions
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    paths.retain(|path| within(&scope_set, path) && !within(&excluded_set, path));
    validate_windows_aliases(&paths)?;
    let mut entries = Vec::new();
    let mut texts = BTreeMap::new();
    let mut bytes_read = 0;
    for path in paths {
        budget.check()?;
        let old = before.get(&path);
        let indexed = index.get(&path);
        let tracked = old.is_some() || indexed.is_some();
        let mut entry = WorkingTreeEntryV1 {
            path: path.clone(),
            kind: "regular_file".into(),
            tracked,
            byte_length: None,
            sha256: None,
            executable: false,
            materialization: "unavailable".into(),
            document_revision_id: None,
            diagnostic: None,
        };
        if indexed.or(old).is_some_and(|entry| entry.mode == "160000") {
            entry.kind = "gitlink".into();
            entry.diagnostic = Some("Submodule/gitlink source is not followed".into());
        } else {
            match read_disk(root, &path, budget)? {
                DiskFile::Missing => {
                    if !tracked {
                        return Err(eyre!("untracked source disappeared during capture: {path}"));
                    }
                    entry.kind = "deleted".into();
                    entry.diagnostic = Some("File is absent on disk".into());
                }
                DiskFile::Unsupported(diagnostic) => {
                    entry.kind = "symlink".into();
                    entry.diagnostic = Some(diagnostic);
                }
                DiskFile::Regular { bytes, executable } => {
                    bytes_read += bytes.len() as u64;
                    if bytes_read > TOTAL_LIMIT {
                        return Err(eyre!(
                            "capture exceeds {TOTAL_LIMIT} aggregate bytes at {path}"
                        ));
                    }
                    // Windows has no Unix executable bit. Preserve Git's indexed mode; never use staged file contents.
                    entry.executable = if cfg!(windows) {
                        indexed.or(old).is_some_and(|entry| entry.mode == "100755")
                    } else {
                        executable
                    };
                    entry.byte_length = Some(bytes.len() as u64);
                    entry.sha256 = Some(sha256(&bytes));
                    let mut blob = Sha1::new();
                    blob.update(format!("blob {}\0", bytes.len()).as_bytes());
                    blob.update(&bytes);
                    let blob = format!("{:x}", blob.finalize());
                    let unchanged = old.is_some_and(|old| {
                        old.regular()
                            && old.object == blob
                            && (old.mode == "100755") == entry.executable
                    });
                    if unchanged {
                        entry.materialization = "unchanged".into();
                    } else if bytes.len() > TEXT_LIMIT {
                        entry.materialization = "oversized".into();
                        entry.diagnostic =
                            Some(format!("Text preview exceeds {TEXT_LIMIT}-byte limit"));
                    } else if let Ok(text) = from_utf8(&bytes)
                        && !bytes.contains(&0)
                    {
                        entry.materialization = "utf8".into();
                        entry.document_revision_id = Some("pending-derived-id".into());
                        texts.insert(path.clone(), text.into());
                    } else {
                        entry.materialization = "binary".into();
                        entry.diagnostic = Some("File is binary or not valid UTF-8 text".into());
                    }
                }
            }
        }
        entries.push(entry);
    }
    // Re-observe HEAD and index after the file reads within each pass as well.
    let end = read_index(repo, budget, scopes, untracked)?;
    if resolve(budget, repo, "HEAD", "commit")? != head
        || end.entries != index
        || end.untracked != others
    {
        return Err(eyre!(
            "HEAD/index/untracked paths changed during working-tree capture"
        ));
    }
    Ok(Observation {
        head,
        tree,
        index,
        entries,
        exclusions,
        texts,
        bytes_read,
    })
}

fn read_blobs(
    budget: &CaptureBudget,
    repo: &gix::Repository,
    paths: &BTreeMap<String, GitEntry>,
    mut total: u64,
) -> eyre::Result<BTreeMap<String, Vec<u8>>> {
    let mut bodies = BTreeMap::new();
    let mut result = BTreeMap::new();
    for (path, entry) in paths {
        budget.check()?;
        let id = ObjectId::from_hex(entry.object.as_bytes())?;
        let bytes = match bodies.entry(id) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(vacant) => {
                let header = repo.find_header(id)?;
                eyre::ensure!(
                    header.kind() == objs::Kind::Blob,
                    "expected before blob {id}"
                );
                eyre::ensure!(
                    header.size() <= FILE_LIMIT,
                    "before blob {id} exceeds {FILE_LIMIT}-byte read limit"
                );
                eyre::ensure!(
                    header.size() <= TOTAL_LIMIT - total,
                    "capture including before bytes exceeds {TOTAL_LIMIT} at {path}"
                );
                vacant.insert(repo.find_object(id)?.detach().data)
            }
        };
        total += bytes.len() as u64;
        eyre::ensure!(
            total <= TOTAL_LIMIT,
            "capture including before bytes exceeds {TOTAL_LIMIT} at {path}"
        );
        result.insert(path.clone(), bytes.clone());
    }
    Ok(result)
}

fn canonical_prefixes(paths: Vec<String>) -> eyre::Result<Vec<String>> {
    if paths.len() > PATH_LIMIT {
        return Err(eyre!("too many capture scope/exclusion paths"));
    }
    let paths = paths.into_iter().collect::<BTreeSet<_>>();
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for path in &paths {
        release_review_capture::validate_path(path, true)?;
        if !within(&seen, path) {
            result.push(path.clone());
            seen.insert(path.as_str());
        }
    }
    Ok(result)
}

fn within(prefixes: &BTreeSet<&str>, path: &str) -> bool {
    prefixes.contains(".")
        || prefixes.contains(path)
        || path
            .match_indices('/')
            .any(|(i, _)| prefixes.contains(&path[..i]))
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "basename is explicitly ASCII-lowercased before all policy comparisons"
)]
fn sensitive_untracked_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".pem")
        || name.ends_with(".key")
        || matches!(
            name.as_str(),
            "id_rsa" | "id_ed25519" | "credentials" | "credentials.json" | "credentials.toml"
        )
}

fn validate_windows_aliases(paths: &BTreeSet<String>) -> eyre::Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let mut seen = BTreeSet::new();
    for path in paths {
        if !seen.insert(path.to_lowercase())
            || path.split('/').any(|part| part.ends_with(['.', ' ']))
        {
            return Err(eyre!(
                "capture refuses case-colliding or normalized Windows path alias: {path}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use super::*;
    use crate::git_fixture;
    use crate::release_review_v1::WORKING_TREE_SCHEMA;
    use crate::release_review_v1::parse;
    use crate::release_review_v1::query;
    use crate::release_review_v1::to_canonical_json;
    use crate::release_review_working_tree_materialize::materialize;
    use crate::release_review_working_tree_materialize::materialize_observation;
    use gix::index::entry::Flags;
    use gix::index::entry::Mode;
    use gix::index::write::Options as IndexWriteOptions;
    use std::fs;
    use std::process::Command;

    fn git(root: &Path, args: &[&str]) -> Vec<u8> {
        let output = Command::new("git")
            .args([
                "-c",
                "user.name=SFM capture test",
                "-c",
                "user.email=sfm-capture@example.invalid",
            ])
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn fixture() -> (tempfile::TempDir, WorkingTreeReviewConfig) {
        let root = tempfile::tempdir().unwrap();
        gix::init(root.path()).unwrap();
        fs::create_dir(root.path().join("src")).unwrap();
        for (name, text) in [
            ("A.java", "class A { int old; }\n"),
            ("Keep.java", "class Keep {}\n"),
            ("Removed.java", "class Removed {}\n"),
        ] {
            fs::write(root.path().join("src").join(name), text).unwrap();
        }
        fs::write(root.path().join(".gitignore"), "src/ignored.txt\n").unwrap();
        git_fixture::stage(root.path(), ".");
        git_fixture::commit(root.path(), "capture fixture baseline");
        let config = WorkingTreeReviewConfig {
            repository_root: root.path().to_owned(),
            lane_id: "1.19.2".into(),
            repository_id: "fixture".into(),
            before: "HEAD".into(),
            scope_paths: vec!["src".into()],
            excluded_paths: Vec::new(),
            include_untracked: true,
            review_evidence_path: "review.sfm-review.json".into(),
        };
        (root, config)
    }

    #[test]
    fn local_revision_reads_match_git_and_keep_deadline_enforcement() {
        let (root, _) = fixture();
        let cancellation = CancellationToken::new();
        let budget = CaptureBudget::new(&cancellation);
        let repo = capture_repository(root.path()).unwrap();
        let head = resolve(&budget, &repo, "HEAD", "commit").unwrap();
        for revision in ["HEAD", head.as_str()] {
            for kind in ["commit", "tree"] {
                let expected = git(
                    root.path(),
                    &["rev-parse", &format!("{revision}^{{{kind}}}")],
                );
                assert_eq!(
                    resolve(&budget, &repo, revision, kind).unwrap(),
                    from_utf8(&expected).unwrap().trim()
                );
            }
        }
        let expired = CaptureBudget::with_timeout(&cancellation, Duration::ZERO);
        assert!(
            resolve(&expired, &repo, "HEAD", "commit")
                .unwrap_err()
                .to_string()
                .contains("deadline")
        );
    }

    #[test]
    fn captured_files_use_disk_not_index_and_preserve_git_and_source_bytes() {
        let (root, config) = working_tree_with_staged_and_unstaged_changes();
        let index_before = fs::read(root.path().join(".git/index")).unwrap();
        let head_before = git_fixture::head(root.path());
        let captured = capture(&config, &CancellationToken::new()).unwrap();
        assert_eq!(
            captured.after_text["src/A.java"],
            "class A { int finalDisk; }\n"
        );
        assert_eq!(
            captured.before_bytes["src/A.java"],
            b"class A { int old; }\n"
        );
        assert!(
            captured
                .capture
                .entries
                .iter()
                .any(|entry| entry.path == "src/New.java" && !entry.tracked)
        );
        assert!(
            captured
                .capture
                .entries
                .iter()
                .any(|entry| entry.path == "src/Removed.java" && entry.kind == "deleted")
        );
        assert!(
            captured
                .capture
                .entries
                .iter()
                .any(|entry| entry.path == "src/Keep.java" && entry.materialization == "unchanged")
        );
        assert!(
            captured
                .capture
                .entries
                .iter()
                .any(|entry| entry.path == "src/Raw.bin" && entry.materialization == "binary")
        );
        assert!(!captured.capture.entries.iter().any(|entry| matches!(
            entry.path.rsplit_once('.'),
            Some((_, "env"))
        )
            || entry.path.ends_with("ignored.txt")));
        assert!(captured.capture.excluded_paths.contains(&"src/.env".into()));
        assert_eq!(
            index_before,
            fs::read(root.path().join(".git/index")).unwrap()
        );
        assert_eq!(head_before, git_fixture::head(root.path()));
        assert_eq!(
            fs::read_to_string(root.path().join("src/A.java")).unwrap(),
            captured.after_text["src/A.java"]
        );
        assert!(!root.path().join("review.sfm-review.json").exists());
        let again = capture(&config, &CancellationToken::new()).unwrap();
        assert_eq!(captured.capture.id, again.capture.id);
        assert!(
            scope_matches(&config, &captured.capture, &CancellationToken::new())
                .unwrap()
                .0,
            "dirty tracked and untracked bytes are current when they match the capture"
        );
        fs::write(root.path().join("outside.txt"), "not in scope").unwrap();
        git_fixture::stage(root.path(), "outside.txt");
        git_fixture::commit(root.path(), "outside scope");
        assert!(
            scope_matches(&config, &captured.capture, &CancellationToken::new())
                .unwrap()
                .0,
            "an outside-scope commit does not stale captured source bytes"
        );
        fs::write(root.path().join("src/A.java"), "changed later").unwrap();
        assert!(
            !scope_matches(&config, &captured.capture, &CancellationToken::new())
                .unwrap()
                .0
        );
        assert_eq!(
            captured.after_text["src/A.java"], "class A { int finalDisk; }\n",
            "saved evidence must be detached from disk"
        );
        assert_ne!(
            captured.capture.id,
            capture(&config, &CancellationToken::new())
                .unwrap()
                .capture
                .id
        );
        assert_materialized_capture(&config, captured, again);
    }

    fn assert_materialized_capture(
        config: &WorkingTreeReviewConfig,
        captured: WorkingTreeReviewInputs,
        again: WorkingTreeReviewInputs,
    ) {
        let captured_id = captured.capture.id.clone();
        let review = materialize(config, captured).unwrap();
        let observation = materialize_observation(config, again).unwrap();
        assert_eq!(observation.review_session.comments.len(), 0);
        assert_eq!(observation.review_session.style_rules.len(), 0);
        assert_ne!(review.review_units.len(), 0);
        assert_eq!(review.review_units, observation.review_units);
        assert_eq!(review.corpus_documents, observation.corpus_documents);
        assert_eq!(
            review.review_session.revision_lanes,
            observation.review_session.revision_lanes
        );
        for expression in [
            format!("1.19.2 {captured_id}"),
            format!("(1.19.2 {captured_id}) difference effective(#approved)"),
            format!("effective(#approved) intersect 1.19.2 {captured_id}"),
        ] {
            assert_eq!(
                query(&review, &expression).unwrap(),
                query(&observation, &expression).unwrap(),
                "synthetic comments must not determine working-tree coverage"
            );
        }
        assert_eq!(review.schema, WORKING_TREE_SCHEMA);
        assert_eq!(
            review.review_session.revision_lanes[0].after.id,
            captured_id
        );
        assert!(
            review
                .review_units
                .iter()
                .any(|unit| unit.path_after.as_deref() == Some("src/New.java"))
        );
        assert!(
            review
                .review_units
                .iter()
                .any(
                    |unit| unit.path_before.as_deref() == Some("src/Removed.java")
                        && unit.path_after.is_none()
                )
        );
        assert_eq!(
            review.review_session.revision_lanes[0]
                .after
                .documents
                .iter()
                .find(|doc| doc.path == "src/A.java")
                .unwrap()
                .text,
            "class A { int finalDisk; }\n",
            "materialization may not reread newer disk contents"
        );
        assert!(
            query(
                &review,
                &format!("effective(#approved) intersect 1.19.2 {captured_id}")
            )
            .unwrap()
            .review_unit_ids
            .is_empty(),
            "new captures cannot inherit approval"
        );
        let json = to_canonical_json(&review).unwrap();
        assert_eq!(parse(&json).unwrap(), review);
        assert_ne!(
            query(&review, "unsupported").unwrap().review_unit_ids.len(),
            0
        );
    }

    fn working_tree_with_staged_and_unstaged_changes()
    -> (tempfile::TempDir, WorkingTreeReviewConfig) {
        let (root, config) = fixture();
        fs::write(root.path().join("src/A.java"), "class A { int staged; }\n").unwrap();
        git_fixture::stage(root.path(), "src/A.java");
        fs::write(
            root.path().join("src/A.java"),
            "class A { int finalDisk; }\n",
        )
        .unwrap();
        fs::remove_file(root.path().join("src/Removed.java")).unwrap();
        fs::write(
            root.path().join("src/New.java"),
            "class New { String café; }\n",
        )
        .unwrap();
        fs::write(root.path().join("src/Raw.bin"), [0, 1, 2]).unwrap();
        fs::write(root.path().join("src/ignored.txt"), "ignored sentinel").unwrap();
        fs::write(root.path().join("src/.env"), "secret sentinel").unwrap();
        (root, config)
    }

    #[test]
    fn a_changed_file_or_new_untracked_path_between_passes_refuses_capture() {
        let (root, config) = fixture();
        let result = capture_with_between_passes(&config, &CancellationToken::new(), || {
            fs::write(root.path().join("src/A.java"), "concurrent edit").unwrap();
        });
        drop(result.unwrap_err());
        let result = capture_with_between_passes(&config, &CancellationToken::new(), || {
            fs::write(root.path().join("src/New.java"), "new path during capture").unwrap();
        });
        drop(result.unwrap_err());
        assert!(!root.path().join("review.sfm-review.json").exists());
    }

    #[test]
    fn tracked_only_explicit_scope_and_cancel_are_honored() {
        let (root, mut config) = fixture();
        fs::write(root.path().join("src/New.java"), "new").unwrap();
        config.include_untracked = false;
        assert!(
            !capture(&config, &CancellationToken::new())
                .unwrap()
                .capture
                .entries
                .iter()
                .any(|e| !e.tracked)
        );
        config.scope_paths = Vec::new();
        drop(capture(&config, &CancellationToken::new()).unwrap_err());
        config.scope_paths = vec!["../outside".into()];
        drop(capture(&config, &CancellationToken::new()).unwrap_err());
        let cancellation = CancellationToken::new();
        cancellation.request_cancel("test cancellation");
        drop(capture(&config, &cancellation).unwrap_err());
    }

    #[test]
    fn capture_rejects_conflicted_index_entries_and_unsafe_scopes() {
        let (root, config) = fixture();
        let repo = capture_repository(root.path()).unwrap();
        let mut index = repo.open_index().unwrap();
        let pos = index
            .entry_index_by_path_and_stage("src/A.java".into(), Stage::Unconflicted)
            .unwrap();
        let entry = &mut index.entries_mut()[pos];
        entry.flags |= Flags::STAGE_MASK;
        index.write(IndexWriteOptions::default()).unwrap();
        let err = capture(&config, &CancellationToken::new()).unwrap_err();
        assert!(err.to_string().contains("unmerged/conflicted"), "{err:#}");
        drop(canonical_prefixes(vec!["src/../escape".into()]).unwrap_err());
        assert_eq!(
            canonical_prefixes(vec!["src/sub".into(), "src".into(), "src".into()]).unwrap(),
            vec!["src"]
        );
    }

    #[test]
    fn staged_deletion_retains_disk_content_and_mode_only_changes_are_represented() {
        let (root, config) = fixture();
        let repo = capture_repository(root.path()).unwrap();
        let mut index = repo.open_index().unwrap();
        index.remove_entries(|_, path, _| path == "src/A.java");
        index
            .entry_mut_by_path_and_stage("src/Keep.java".into(), Stage::Unconflicted)
            .unwrap()
            .mode = Mode::FILE_EXECUTABLE;
        index.write(IndexWriteOptions::default()).unwrap();
        let input = capture(&config, &CancellationToken::new()).unwrap();
        assert_eq!(
            input
                .capture
                .entries
                .iter()
                .find(|entry| entry.path == "src/A.java")
                .unwrap()
                .kind,
            "regular_file"
        );
        let mode = input
            .capture
            .entries
            .iter()
            .find(|entry| entry.path == "src/Keep.java")
            .unwrap();
        assert!(mode.executable);
        assert_eq!(mode.materialization, "utf8");
        let review = materialize(&config, input).unwrap();
        assert!(
            review
                .review_units
                .iter()
                .any(|unit| unit.path_after.as_deref() == Some("src/Keep.java"))
        );
    }

    #[test]
    fn oversized_text_has_a_limitation_and_hard_read_limit_refuses_before_reading() {
        let (root, config) = fixture();
        fs::write(
            root.path().join("src/Large.txt"),
            vec![b'x'; TEXT_LIMIT + 1],
        )
        .unwrap();
        let input = capture(&config, &CancellationToken::new()).unwrap();
        assert_eq!(
            input
                .capture
                .entries
                .iter()
                .find(|entry| entry.path == "src/Large.txt")
                .unwrap()
                .materialization,
            "oversized"
        );
        let review = materialize(&config, input).unwrap();
        assert!(
            review
                .review_units
                .iter()
                .any(|unit| unit.path_after.as_deref() == Some("src/Large.txt"))
        );
        fs::OpenOptions::new()
            .write(true)
            .open(root.path().join("src/Large.txt"))
            .unwrap()
            .set_len(FILE_LIMIT + 1)
            .unwrap();
        assert!(
            capture(&config, &CancellationToken::new())
                .unwrap_err()
                .to_string()
                .contains("read limit")
        );
    }
}
