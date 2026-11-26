//! Bounded diagnostics for registered version checkouts, separate from Git pins.
//! gix reads registered worktrees, indexes and ignore rules without updating them.

use super::candidate_lock::checked_directory;
use super::oracle::in_scope;
use super::projection_definition::SUPPORTED_TARGETS;
#[cfg(test)]
use super::release_baseline::frozen_git_command;
use crate::cancellation::CancellationToken;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use gix::bstr::ByteSlice;
use gix::open::Options;
use std::collections::BTreeMap;
use std::path::Path;
use std::str::from_utf8;
use std::time::Duration;
use std::time::Instant;

const MAX_WORKTREES: usize = 128;
const MAX_OUTPUT: usize = 2 * 1024 * 1024;
const MAX_RECORDS: usize = 20_000;
const PREFIX: &str = "platform/minecraft/";

#[derive(Clone, Debug, Facet)]
pub struct CheckoutObservations {
    pub schema: String,
    pub method: String,
    pub complete: bool,
    pub ignored_policy: String,
    pub errors: Vec<String>,
    pub targets: Vec<CheckoutObservation>,
}

impl CheckoutObservations {
    #[must_use]
    pub fn summary(&self) -> String {
        let dirty = self
            .targets
            .iter()
            .filter(|row| !row.changes.is_empty())
            .count();
        format!(
            "{}: {dirty} checkouts have in-scope authored changes; committed oracle pins are unchanged; see source_checkout_details",
            if self.complete {
                "inspected"
            } else {
                "incomplete_observation"
            }
        )
    }
}

#[derive(Clone, Debug, Facet)]
pub struct CheckoutObservation {
    pub target_id: String,
    pub registered_checkouts: usize,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub observation: String,
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub excluded_status_records: usize,
    pub changes: Vec<CheckoutChange>,
    pub ignored_source_paths: Vec<String>,
    pub hidden_index_paths: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct CheckoutChange {
    pub status: String,
    pub path: String,
    pub original_path: Option<String>,
}

/// Observe existing registered checkouts without changing oracle identities.
///
/// # Errors
/// Cancellation propagates. Discovery and individual checkout failures are
/// explicit report diagnostics; they cannot become a successful clean row.
pub fn observe(root: &Path, cancellation: &CancellationToken) -> Result<CheckoutObservations> {
    cancellation.bail_if_cancelled()?;
    let mut report = CheckoutObservations {
        schema: "sfm:oracle_checkout_observations@1".into(),
        method: "bounded_read_only_gix".into(),
        complete: false,
        ignored_policy: "Ignored source/gradle/codestyles files are listed separately; they are not ordinary untracked authoring. Build/cache/world/IDE output outside oracle scope is not enumerated. Configured external filters are disabled during observation.".into(),
        errors: Vec::new(),
        targets: SUPPORTED_TARGETS.iter().map(|(target, _)| CheckoutObservation {
            target_id: (*target).into(), registered_checkouts: 0, branch: None, head: None,
            observation: "no_registered_checkout".into(), staged: 0, unstaged: 0, untracked: 0,
            excluded_status_records: 0, changes: Vec::new(), ignored_source_paths: Vec::new(),
            hidden_index_paths: Vec::new(), errors: Vec::new(),
        }).collect(),
    };
    let budget = Budget {
        cancellation,
        deadline: Instant::now() + Duration::from_secs(45),
    };
    let repositories = match discover(root, &budget) {
        Ok(repositories) => repositories,
        Err(error) => {
            cancellation.bail_if_cancelled()?;
            report
                .errors
                .push(format!("Checkout discovery failed: {error:#}"));
            return Ok(report);
        }
    };
    for row in &mut report.targets {
        cancellation.bail_if_cancelled()?;
        let Some(repositories) = repositories.get(&row.target_id) else {
            continue;
        };
        row.registered_checkouts = repositories.len();
        if repositories.len() != 1 {
            row.observation = "ambiguous_registered_checkouts".into();
            row.errors
                .push("More than one checkout claims the exact version branch".into());
            continue;
        }
        let repository = &repositories[0];
        match inspect(repository, &budget, row) {
            Ok(()) => row.observation = "inspected".into(),
            Err(error) => {
                cancellation.bail_if_cancelled()?;
                row.observation = "observation_failed".into();
                row.errors.push(format!("{error:#}"));
            }
        }
    }
    report.complete = report.errors.is_empty()
        && report
            .targets
            .iter()
            .all(|row| row.observation == "inspected" && row.errors.is_empty());
    Ok(report)
}

fn discover(root: &Path, budget: &Budget<'_>) -> Result<BTreeMap<String, Vec<gix::Repository>>> {
    budget.check()?;
    let options = Options::isolated()
        .strict_config(true)
        .config_overrides(["gitoxide.objects.noReplace=true"]);
    let repository = gix::open_opts(root, options)?;
    let proxies = repository.worktrees()?;
    ensure!(
        proxies.len() <= MAX_WORKTREES,
        "Too many registered worktrees to observe"
    );
    let mut repositories = vec![repository.main_repo()?];
    for proxy in proxies {
        budget.check()?;
        repositories.push(proxy.into_repo_with_possibly_inaccessible_worktree()?);
    }
    let mut selected: BTreeMap<String, Vec<gix::Repository>> = BTreeMap::new();
    for mut repository in repositories {
        budget.check()?;
        let _ = repository.clear_namespace();
        repository.objects.ignore_replacements = true;
        if let Some(branch) = repository.head_name()? {
            let branch = branch.as_bstr().to_str()?;
            if let Some(target) = branch
                .strip_prefix("refs/heads/")
                .filter(|target| SUPPORTED_TARGETS.iter().any(|(id, _)| id == target))
            {
                selected
                    .entry(target.to_owned())
                    .or_default()
                    .push(repository);
            }
        }
    }
    Ok(selected)
}

fn inspect(
    repository: &gix::Repository,
    budget: &Budget<'_>,
    row: &mut CheckoutObservation,
) -> Result<()> {
    let branch = repository
        .head_name()?
        .ok_or_else(|| eyre::eyre!("Version checkout became detached"))?;
    row.branch = Some(branch.as_bstr().to_str()?.to_owned());
    row.head = Some(repository.head_id()?.to_string());
    ensure!(
        row.branch.as_deref() == Some(format!("refs/heads/{}", row.target_id).as_str()),
        "Version checkout branch changed during discovery"
    );
    let root = checked_directory(
        repository
            .workdir()
            .ok_or_else(|| eyre::eyre!("Registered checkout has no working directory"))?,
    )?;
    let mut status_repository = super::named_root::policy_repository(&root)?;
    {
        let mut config = status_repository.config_snapshot_mut();
        let filters: Vec<_> = config
            .sections_by_name("filter")
            .into_iter()
            .flatten()
            .map(|section| section.id())
            .collect();
        ensure!(
            filters.len() <= 128,
            "Too many configured filters to inspect safely"
        );
        for id in filters {
            config.remove_section_by_id(id);
        }
        config.commit()?;
    }
    let mut status_size = 0;
    for entry in budget.status(&status_repository)? {
        let path = entry
            .path
            .utf8
            .ok_or_else(|| eyre::eyre!("Checkout status path is not UTF-8"))?;
        let previous = entry
            .previous_path
            .map(|path| {
                path.utf8
                    .ok_or_else(|| eyre::eyre!("Checkout rename origin is not UTF-8"))
            })
            .transpose()?;
        status_size += path.len() + 4 + previous.as_ref().map_or(0, |p| p.len() + 1);
        ensure!(
            status_size <= MAX_OUTPUT,
            "Checkout status exceeds its output budget"
        );
        if relevant(&path) || previous.as_deref().is_some_and(relevant) {
            let status = format!("{}{}", entry.index_status, entry.worktree_status);
            if status == "??" {
                row.untracked += 1;
            } else {
                row.staged += usize::from(entry.index_status != ' ');
                row.unstaged += usize::from(entry.worktree_status != ' ');
            }
            row.changes.push(CheckoutChange {
                status,
                path,
                original_path: previous,
            });
        } else {
            row.excluded_status_records += 1;
        }
    }
    row.changes.sort_by(|a, b| {
        (&a.path, &a.original_path, &a.status).cmp(&(&b.path, &b.original_path, &b.status))
    });
    let index = status_repository.index_or_empty()?;
    for entry in index.entries() {
        budget.check()?;
        let bytes = entry.path(&index);
        if bytes.starts_with(PREFIX.as_bytes()) {
            let path = text_path(bytes)?;
            if relevant(&path)
                && entry.flags.intersects(
                    gix::index::entry::Flags::SKIP_WORKTREE
                        | gix::index::entry::Flags::ASSUME_VALID,
                )
            {
                row.hidden_index_paths.push(path.clone());
            }
        }
    }
    if !row.hidden_index_paths.is_empty() {
        row.errors.push(
            "Index flags hide in-scope paths from ordinary status; clean authoring is unproven"
                .into(),
        );
    }
    let mut ignored = IgnoredSources::default();
    let options = status_repository
        .dirwalk_options()?
        .empty_patterns_match_prefix(false)
        .emit_ignored(Some(gix::dir::walk::EmissionMode::Matching));
    let patterns = ["src", "gradle", "codestyles"]
        .map(|name| gix::bstr::BString::from(format!(":(top,literal)platform/minecraft/{name}")));
    budget.interruptible(|flag| {
        status_repository.dirwalk(&index, patterns, &flag, options, &mut ignored)?;
        Ok(())
    })?;
    if let Some(error) = ignored.error {
        return Err(error);
    }
    ignored.paths.sort();
    row.ignored_source_paths = ignored.paths;
    row.hidden_index_paths.sort();
    ensure!(
        repository.head_name()?.as_ref() == Some(&branch)
            && repository.head_id()?.to_string() == row.head.as_deref().unwrap_or_default(),
        "Version checkout HEAD changed during observation; rerun before accepting it"
    );
    Ok(())
}

fn text_path(bytes: &[u8]) -> Result<String> {
    let path =
        from_utf8(bytes).wrap_err("Checkout path is not UTF-8; refusing lossy observation")?;
    ensure!(
        !path.starts_with('/') && path.split('/').all(|part| !matches!(part, "" | "." | "..")),
        "Unsafe checkout path"
    );
    Ok(path.to_owned())
}

fn relevant(path: &str) -> bool {
    path.strip_prefix(PREFIX).is_some_and(in_scope)
}

#[derive(Default)]
struct IgnoredSources {
    paths: Vec<String>,
    bytes: usize,
    error: Option<eyre::Report>,
}

impl gix::dir::walk::Delegate for IgnoredSources {
    fn emit(
        &mut self,
        entry: gix::dir::EntryRef<'_>,
        _: Option<gix::dir::entry::Status>,
    ) -> gix::dir::walk::Action {
        if matches!(entry.status, gix::dir::entry::Status::Ignored(_))
            && entry.disk_kind != Some(gix::dir::entry::Kind::Directory)
        {
            self.bytes += entry.rela_path.len() + 1;
            let path = if self.paths.len() >= MAX_RECORDS || self.bytes > MAX_OUTPUT {
                Err(eyre::eyre!(
                    "Ignored checkout paths exceed the observation budget"
                ))
            } else {
                text_path(&entry.rela_path)
            };
            match path {
                Ok(path) => self.paths.push(path),
                Err(error) => {
                    self.error = Some(error);
                    return std::ops::ControlFlow::Break(());
                }
            }
        }
        std::ops::ControlFlow::Continue(())
    }
}

struct Budget<'a> {
    cancellation: &'a CancellationToken,
    deadline: Instant,
}

impl Budget<'_> {
    fn check(&self) -> Result<()> {
        self.cancellation.bail_if_cancelled()?;
        ensure!(
            Instant::now() < self.deadline,
            "Checkout observation exceeded its 45-second budget"
        );
        Ok(())
    }

    fn status(
        &self,
        repository: &gix::Repository,
    ) -> Result<Vec<crate::release_review_git::WorkingTreeChange>> {
        self.interruptible(|flag| {
            crate::git_read::working_tree_status_interruptible(
                repository,
                gix::status::UntrackedFiles::Files,
                &["platform/minecraft".to_owned()],
                flag,
                MAX_RECORDS,
                MAX_OUTPUT,
                true,
            )
        })
    }

    fn interruptible<T>(
        &self,
        operation: impl FnOnce(std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<T>,
    ) -> Result<T> {
        self.check()?;
        let interrupt = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let result = std::thread::scope(|scope| {
            let (done, completion) = std::sync::mpsc::channel::<()>();
            let flag = interrupt.clone();
            scope.spawn(move || {
                loop {
                    if self.check().is_err() {
                        flag.store(true, std::sync::atomic::Ordering::Release);
                        break;
                    }
                    match completion.recv_timeout(Duration::from_millis(10)) {
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        _ => break,
                    }
                }
            });
            let result = operation(interrupt);
            drop(done);
            result
        });
        self.check()?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git(root: &Path, args: &[&str]) -> String {
        let output = frozen_git_command(root)
            .args([
                "-c",
                "user.name=Oracle fixture",
                "-c",
                "user.email=oracle@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.fsmonitor=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "fixture Git failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn observer_preserves_index_refs_sources_and_disables_configured_commands() {
        let temp = tempfile::tempdir().unwrap();
        let linked = tempfile::tempdir().unwrap();
        let root = temp.path();
        git(root, &["init", "--quiet", "--initial-branch=1.19.2"]);
        let source = root.join("platform/minecraft/src/main/java/A.java");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, "class A {}\n").unwrap();
        fs::write(
            root.join(".gitignore"),
            "/platform/minecraft/src/main/antlr/sfml/.antlr/\n",
        )
        .unwrap();
        fs::write(
            root.join(".gitattributes"),
            "platform/minecraft/src/main/java/A.java filter=oracle_fixture\n",
        )
        .unwrap();
        crate::git_fixture::stage(root, ".");
        crate::git_fixture::commit(root, "fixture");
        git(
            root,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "1.19.4",
                linked.path().to_str().unwrap(),
            ],
        );
        fs::write(&source, "class A { int staged; }\n").unwrap();
        crate::git_fixture::stage(root, "platform/minecraft/src/main/java/A.java");
        fs::write(&source, "class A { int staged; int unstaged; }\n").unwrap();
        fs::write(
            root.join("platform/minecraft/src/main/java/new file.java"),
            "class B {}\n",
        )
        .unwrap();
        let ignored = root.join("platform/minecraft/src/main/antlr/sfml/.antlr/Generated.java");
        fs::create_dir_all(ignored.parent().unwrap()).unwrap();
        fs::write(ignored, "generated\n").unwrap();
        for key in [
            "filter.oracle_fixture.clean",
            "filter.oracle_fixture.process",
            "core.fsmonitor",
        ] {
            git(
                root,
                &["config", key, "echo unexpected > configured-command-ran"],
            );
        }
        let before_index = fs::read(root.join(".git/index")).unwrap();
        let before_refs = [
            ".git/HEAD",
            ".git/refs/heads/1.19.2",
            ".git/refs/heads/1.19.4",
        ]
        .map(|path| fs::read(root.join(path)).unwrap());
        let linked_index = gix::open_opts(linked.path(), gix::open::Options::isolated())
            .unwrap()
            .git_dir()
            .join("index");
        let before_linked_index = fs::read(&linked_index).unwrap();
        let before_head = crate::git_fixture::head(root);
        let before_source = fs::read(&source).unwrap();
        let report = observe(root, &CancellationToken::new()).unwrap();
        let row = &report.targets[0];
        assert_eq!(row.observation, "inspected", "{:?}", row.errors);
        assert_eq!((row.staged, row.unstaged, row.untracked), (1, 1, 1));
        assert_eq!(row.branch.as_deref(), Some("refs/heads/1.19.2"));
        assert_eq!(row.head.as_deref(), Some(before_head.as_str()));
        assert_eq!(
            row.ignored_source_paths,
            ["platform/minecraft/src/main/antlr/sfml/.antlr/Generated.java"]
        );
        assert!(!root.join("configured-command-ran").exists());
        assert_eq!(before_index, fs::read(root.join(".git/index")).unwrap());
        assert_eq!(
            before_refs,
            [
                ".git/HEAD",
                ".git/refs/heads/1.19.2",
                ".git/refs/heads/1.19.4"
            ]
            .map(|path| fs::read(root.join(path)).unwrap())
        );
        assert_eq!(before_linked_index, fs::read(linked_index).unwrap());
        assert_eq!(before_head, crate::git_fixture::head(root));
        assert_eq!(before_source, fs::read(source).unwrap());
        assert_eq!(
            report.targets[1].observation, "inspected",
            "{:?}",
            report.targets[1].errors
        );
        assert_eq!(
            report.targets[1].branch.as_deref(),
            Some("refs/heads/1.19.4")
        );
        assert!(!report.complete); // Eight explicit no-checkout observations.
        assert!(
            report.targets[2..]
                .iter()
                .all(|row| row.observation == "no_registered_checkout")
        );
    }
}
