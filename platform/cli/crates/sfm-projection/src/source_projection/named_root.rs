//! Read-only destination and Git policy checks for catalog-owned projections.
//!
//! The catalog supplies the exact nested root and environment. Names do not
//! imply release/dev policy, and no output-root override is accepted here.

use super::checked_path::checked_directory;
use super::projection_definitions::ProjectionDefinitions;
use super::projection_environment::ProjectionEnvironment;
use super::projection_name::ProjectionName;
use super::sync::ProjectedArtifact;
use super::sync::existing_omitted_outputs;
use super::sync::validate_catalog_artifacts;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use gix::AttributeStack;
use gix::bstr::ByteSlice as _;
use gix::index::State;
use gix::index::entry::Mode;
use gix::open::Options;
use gix::open::Permissions;
use gix::open::permissions as open_permissions;
use gix::sec::Permission;
use gix::worktree::Index;
use gix::worktree::stack;
use rayon::ThreadPool;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
#[cfg(test)]
use std::io::Write as _;
use std::iter;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
#[cfg(test)]
use std::process::Command;
#[cfg(test)]
use std::process::Output;
#[cfg(test)]
use std::process::Stdio;
#[cfg(test)]
use std::thread;

const MAX_POLICY_PATH_BYTES: usize = 8 * 1024 * 1024;
#[cfg(test)]
const MAX_GIT_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

/// Derive a safe exact root and enforce its catalog-selected Git policy.
///
/// Callers load/validate the feature registry separately before rendering.
/// This function validates all catalog root relationships and all prospective
/// artifacts, inspects existing path components, and only reads Git metadata.
/// It does not create directories, stage files, or change ignore rules.
///
/// # Errors
/// Rejects invalid catalog roots/artifacts, non-worktree roots, aliases,
/// reparse/non-directory components, tracked development files, unignored
/// development outputs, and ignored release outputs. An unborn Git worktree
/// is valid; no release or source history is read.
pub fn catalog_projection_root(
    repo_root: &Path,
    catalog: &ProjectionDefinitions,
    key: &str,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
) -> Result<PathBuf> {
    catalog_selection_root(repo_root, catalog, key, artifacts, &BTreeSet::new())
}

///
/// # Errors
/// Fails if the projection directory does not match the selected catalog project.
pub fn catalog_selection_root(
    repo_root: &Path,
    catalog: &ProjectionDefinitions,
    key: &str,
    artifacts: &BTreeMap<String, ProjectedArtifact>,
    omitted: &BTreeSet<String>,
) -> Result<PathBuf> {
    catalog_projection_roots(
        repo_root,
        catalog,
        &[CatalogOutputs {
            key,
            artifacts,
            omitted,
        }],
    )?
    .remove(key)
    .ok_or_else(|| eyre::eyre!("requested root was not validated: {key}"))
}

pub struct CatalogOutputs<'a> {
    pub key: &'a str,
    pub artifacts: &'a BTreeMap<String, ProjectedArtifact>,
    pub omitted: &'a BTreeSet<String>,
}

/// Validate every prospective write or removal in a batch with shared Git queries.
///
/// # Errors
/// Fails if any projection directory cannot be checked.
pub fn catalog_projection_roots(
    repo_root: &Path,
    catalog: &ProjectionDefinitions,
    selections: &[CatalogOutputs<'_>],
) -> Result<BTreeMap<String, PathBuf>> {
    let selections = selections
        .iter()
        .map(|s| {
            validate_catalog_artifacts(s.artifacts)?;
            Ok(CatalogPaths {
                key: s.key,
                selected: s.artifacts.keys().map(String::as_str).collect(),
                omitted: Some(s.omitted),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    check_catalog_roots(repo_root, catalog, &selections, None)?
        .into_iter()
        .map(|(key, root)| Ok((key, root?)))
        .collect()
}

/// Selected paths come from either validated write artifacts or a validated inventory.
/// Only writers need Git policy for omitted files they will remove.
pub(super) struct CatalogPaths<'a> {
    pub key: &'a str,
    pub selected: Vec<&'a str>,
    pub omitted: Option<&'a BTreeSet<String>>,
}

pub(super) fn check_catalog_roots(
    repo_root: &Path,
    catalog: &ProjectionDefinitions,
    selections: &[CatalogPaths<'_>],
    workers: Option<&ThreadPool>,
) -> Result<BTreeMap<String, Result<PathBuf>>> {
    let root = checked_directory(repo_root)?;
    let repository = policy_repository(&root)?;
    catalog.validate_layout()?;
    let requires_index = selections.iter().any(|s| {
        catalog
            .entry(s.key)
            .is_ok_and(|e| e.environment == ProjectionEnvironment::Dev)
    });
    let index = if requires_index {
        Some(repository.index_or_empty()?)
    } else {
        None
    };
    let empty_index = State::new(repository.object_hash());
    let excludes = repository
        .excludes(
            &empty_index,
            None,
            stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
        )?
        .detach();
    let repository = repository.into_sync();
    let check = |chunk: &[CatalogPaths<'_>]| {
        let local = repository.to_thread_local();
        let mut exclusions = AttributeStack::new(excludes.clone(), &local);
        chunk
            .iter()
            .map(|selection| {
                let result =
                    check_catalog_root(&root, catalog, selection, index.as_ref(), &mut exclusions);
                (selection.key.to_owned(), result)
            })
            .collect::<Vec<_>>()
    };
    Ok(match workers {
        Some(pool) => {
            let chunk = selections.len().div_ceil(pool.current_num_threads()).max(1);
            pool.install(|| selections.par_chunks(chunk).flat_map_iter(check).collect())
        }
        None => check(selections).into_iter().collect(),
    })
}

fn check_catalog_root(
    root: &Path,
    catalog: &ProjectionDefinitions,
    selection: &CatalogPaths<'_>,
    index: Option<&Index>,
    excludes: &mut AttributeStack<'_>,
) -> Result<PathBuf> {
    let entry = catalog.entry(selection.key)?;
    let relative = catalog.project_dir(selection.key)?;
    inspect_destination_chain(root, &relative)?;
    let destination = root.join(&relative);
    let relative = relative
        .to_str()
        .ok_or_else(|| eyre::eyre!("catalog destination is not UTF-8"))?
        .replace('\\', "/");
    ProjectionName::validate(&relative)?;
    let development = entry.environment == ProjectionEnvironment::Dev;
    if development {
        let index =
            index.ok_or_else(|| eyre::eyre!("development projections requested the Git index"))?;
        let entries = index.entries();
        let first = entries.partition_point(|e| e.path(index).as_bytes() < relative.as_bytes());
        let folder = format!("{relative}/");
        let first_child = entries.partition_point(|e| e.path(index).as_bytes() < folder.as_bytes());
        ensure!(
            entries
                .get(first)
                .is_none_or(|e| e.path(index).as_bytes() != relative.as_bytes())
                && !entries
                    .get(first_child)
                    .is_some_and(|e| e.path(index).as_bytes().starts_with(folder.as_bytes())),
            "selected development projection contains tracked files; move or review them before generation"
        );
    }
    let removals = match selection.omitted {
        Some(omitted) => existing_omitted_outputs(&destination, omitted)?,
        None => Vec::new(),
    };
    if development
        && excludes
            .at_entry(relative.as_str(), Some(Mode::DIR))?
            .is_excluded()
        && !repo_has_ignore_negations(root, &destination)
    {
        return Ok(destination);
    }
    let mut path_bytes = 0;
    let mut path = format!("{relative}/");
    let prefix_len = path.len();
    for output in selection
        .selected
        .iter()
        .copied()
        .chain(removals.iter().map(String::as_str))
        .chain(iter::once("sfm-projection-ignore-probe"))
    {
        path.truncate(prefix_len);
        path.push_str(output);
        path_bytes += path.len() + 1;
        ensure!(
            path_bytes <= MAX_POLICY_PATH_BYTES,
            "catalog destination policy paths exceed the {MAX_POLICY_PATH_BYTES}-byte limit"
        );
        let ignored = excludes.at_entry(path.as_str(), None)?.is_excluded();
        if development {
            ensure!(
                ignored,
                "development projection `{}` is not completely ignored; add an exact root ignore rule before generation",
                selection.key
            );
        } else {
            ensure!(
                !ignored,
                "release projection `{}` contains ignored outputs; make its complete generated tree trackable before generation",
                selection.key
            );
        }
    }
    Ok(destination)
}

/// Fast-path guard for ignored development roots: if neither root `.gitignore`,
/// `.git/info/exclude`, nor any `.gitignore` along the projection path contains
/// a `!` negation rule, an ignored directory implies every descendant is ignored.
fn repo_has_ignore_negations(repo_root: &Path, destination: &Path) -> bool {
    let has_bang = |file: &Path| -> bool {
        match fs::read_to_string(file) {
            Ok(text) => text.lines().any(|line| line.trim_start().starts_with('!')),
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(_) => true,
        }
    };
    if has_bang(&repo_root.join(".gitignore")) || has_bang(&repo_root.join(".git/info/exclude")) {
        return true;
    }
    let mut current = destination;
    while current.starts_with(repo_root) && current != repo_root {
        if has_bang(&current.join(".gitignore")) {
            return true;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent;
    }
    false
}

fn inspect_destination_chain(root: &Path, relative: &Path) -> Result<()> {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            eyre::bail!("catalog output root contains noncanonical traversal");
        };
        let expected = name
            .to_str()
            .ok_or_else(|| eyre::eyre!("catalog destination component is not UTF-8"))?;
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                ensure!(
                    metadata.is_dir() && !is_reparse(&metadata),
                    "catalog output root traverses a reparse point or non-directory"
                );
                for sibling in fs::read_dir(&current)? {
                    let sibling = sibling?;
                    if let Some(actual) = sibling.file_name().to_str()
                        && actual.eq_ignore_ascii_case(expected)
                    {
                        ensure!(
                            actual == expected,
                            "catalog output root has an existing case alias `{actual}` for `{expected}`"
                        );
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).wrap_err("cannot inspect catalog output parent"),
        }
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata) => ensure!(
                metadata.is_dir() && !is_reparse(&metadata),
                "catalog output root traverses a reparse point or non-directory"
            ),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).wrap_err("cannot inspect catalog output component"),
        }
    }
    ensure!(
        current.starts_with(root) && current != root,
        "catalog output root escapes its repository"
    );
    Ok(())
}

#[tracing::instrument(name = "catalog.git_policy_open", skip_all)]
pub(super) fn policy_repository(root: &Path) -> Result<gix::Repository> {
    // Preserve user/system ignore configuration, but never inherit repository,
    // index, namespace or object-database redirection through GIT_* variables.

    let mut permissions = Permissions::isolated();
    permissions.config = open_permissions::Config::all();
    permissions.config.env = false;
    permissions.env.home = Permission::Allow;
    permissions.env.xdg_config_home = Permission::Allow;
    let mut repository = gix::open_opts(root, Options::default().permissions(permissions))?;
    repository.objects.ignore_replacements = true;
    let reported = repository
        .workdir()
        .ok_or_else(|| eyre::eyre!("catalog generation requires a Git worktree"))?;
    ensure!(
        fs::canonicalize(reported)? == root,
        "catalog repository must be the Git worktree root"
    );
    Ok(repository)
}

#[cfg(test)]
fn git_query(root: &Path, args: &[&str], input: Option<Vec<u8>>) -> Result<Output> {
    let mut command = Command::new("git");
    command
        .arg("-c")
        .arg(format!("safe.directory={}", root.display()));
    // ls-files interprets pathspec magic; its exact directory must be literal.
    // check-ignore instead consumes literal file names and explicitly refuses
    // literal pathspec magic, including inherited GIT_LITERAL_PATHSPECS.
    if args.first() == Some(&"ls-files") {
        command.arg("--literal-pathspecs");
    }
    command
        .arg("-C")
        .arg(root)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_PREFIX")
        .env_remove("GIT_LITERAL_PATHSPECS")
        .env_remove("GIT_GLOB_PATHSPECS")
        .env_remove("GIT_NOGLOB_PATHSPECS")
        .env_remove("GIT_ICASE_PATHSPECS")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .wrap_err("cannot start catalog destination Git query")?;
    let writer = input.map(|bytes| {
        let mut stdin = child.stdin.take().expect("piped Git input was requested");
        thread::spawn(move || stdin.write_all(&bytes))
    });
    // wait_with_output drains stdout/stderr while the bounded input is written,
    // preventing full pipes from deadlocking a large but valid catalog.
    let output = child
        .wait_with_output()
        .wrap_err("cannot finish catalog destination Git query")?;
    if let Some(writer) = writer {
        let written = writer
            .join()
            .map_err(|_panic_payload| eyre::eyre!("catalog Git input writer panicked"))?;
        if matches!(output.status.code(), Some(0 | 1)) {
            written.wrap_err("cannot write catalog Git policy paths")?;
        }
    }
    ensure!(
        output.stdout.len() <= MAX_GIT_OUTPUT_BYTES && output.stderr.len() <= MAX_GIT_OUTPUT_BYTES,
        "catalog Git query exceeds the {MAX_GIT_OUTPUT_BYTES}-byte result limit"
    );
    ensure!(
        matches!(output.status.code(), Some(0 | 1)),
        "catalog Git {} query exited {:?}: {}",
        args.first().unwrap_or(&"unknown"),
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(output)
}

fn is_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        metadata.file_attributes() & 0x0000_0400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
    use super::*;
    use crate::git_fixture;
    use crate::source_projection::core_inputs::CORE_ROOT;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    struct Fixture {
        temp: tempfile::TempDir,
        catalog: ProjectionDefinitions,
        files: BTreeMap<String, ProjectedArtifact>,
    }

    impl Fixture {
        fn new() -> Self {
            Self::with_temp(tempfile::tempdir().unwrap())
        }

        fn with_temp(temp: tempfile::TempDir) -> Self {
            git_fixture::init(temp.path());
            let catalog = ProjectionDefinitions::from_json(r#"{
                "release-looking/custom":{"minecraft_version":"1.19.2","mod_version":"4.34.0","environment":"dev","features":[]},
                "sfm-dev/custom":{"minecraft_version":"1.21","mod_version":"4.34.0","environment":"release","features":[]}
            }"#, &SfmProjectionFeatureRegistry::test_registry([])).unwrap();
            let files = BTreeMap::from([(
                "src/main/java/Example.java".to_owned(),
                ProjectedArtifact {
                    related_references: None,
                    source_path: format!("{CORE_ROOT}/src/main/java/Example.java"),
                    source_bytes: b"class Example {}\n".to_vec(),
                    output_bytes: b"// generated\nclass Example {}\n".to_vec(),
                    overlay: None,
                },
            )]);
            Self {
                temp,
                catalog,
                files,
            }
        }

        fn root(&self, key: &str) -> Result<PathBuf> {
            catalog_projection_root(self.temp.path(), &self.catalog, key, &self.files)
        }

        fn ignore(&self, text: &str) {
            fs::write(self.temp.path().join(".gitignore"), text).unwrap();
        }
    }

    #[test]
    fn an_ignored_release_file_cannot_be_deleted_as_an_omission() {
        let fixture = Fixture::new();
        let relative = "platform/minecraft/projections/sfm-dev/custom";
        let project = fixture.temp.path().join(relative);
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("optional.ps1"), "local").unwrap();
        fixture.ignore(&format!("/{relative}/optional.ps1\n"));
        let omitted = BTreeSet::from(["optional.ps1".to_owned()]);
        let error = catalog_selection_root(
            fixture.temp.path(),
            &fixture.catalog,
            "sfm-dev/custom",
            &fixture.files,
            &omitted,
        )
        .unwrap_err();
        assert!(error.to_string().contains("ignored outputs"));
        assert_eq!(fs::read(project.join("optional.ps1")).unwrap(), b"local");
    }

    #[test]
    fn arbitrary_names_obey_explicit_environment_and_do_not_create_roots() {
        let fixture = Fixture::new();
        fixture.ignore("/platform/minecraft/projections/release-looking/custom/\n");
        let roots = catalog_projection_roots(
            fixture.temp.path(),
            &fixture.catalog,
            &[
                CatalogOutputs {
                    key: "release-looking/custom",
                    artifacts: &fixture.files,
                    omitted: &BTreeSet::new(),
                },
                CatalogOutputs {
                    key: "sfm-dev/custom",
                    artifacts: &fixture.files,
                    omitted: &BTreeSet::new(),
                },
            ],
        )
        .unwrap();
        let dev = &roots["release-looking/custom"];
        let release = &roots["sfm-dev/custom"];
        assert!(dev.ends_with("platform/minecraft/projections/release-looking/custom"));
        assert!(release.ends_with("platform/minecraft/projections/sfm-dev/custom"));
        assert!(!dev.exists() && !release.exists());
        assert!(!fixture.temp.path().join("platform").exists());
    }

    #[test]
    fn development_requires_whole_root_ignore_and_refuses_tracked_children() {
        let fixture = Fixture::new();
        drop(fixture.root("release-looking/custom").unwrap_err());
        fixture.ignore("/platform/minecraft/projections/release-looking/custom/src/\n/platform/minecraft/projections/release-looking/custom/.sfm-source-projection-manifest.json\n");
        drop(fixture.root("release-looking/custom").unwrap_err());
        fixture.ignore("/platform/minecraft/projections/release-looking/custom/\n");
        let root = fixture.root("release-looking/custom").unwrap();
        fs::create_dir_all(&root).unwrap();
        let tracked = root.join("note.txt");
        fs::write(&tracked, b"tracked fixture\n").unwrap();
        let add = git_query(
            fixture.temp.path(),
            &[
                "add",
                "-f",
                "--",
                "platform/minecraft/projections/release-looking/custom/note.txt",
            ],
            None,
        )
        .unwrap();
        assert!(add.status.success());
        let error = fixture
            .root("release-looking/custom")
            .unwrap_err()
            .to_string();
        assert!(error.contains("tracked files"), "{error}");
        assert_eq!(fs::read(tracked).unwrap(), b"tracked fixture\n");
    }

    #[test]
    fn release_outputs_cannot_be_hidden_by_root_or_single_file_ignore_rules() {
        let fixture = Fixture::new();
        fixture.ignore("/platform/minecraft/projections/sfm-dev/custom/\n");
        drop(fixture.root("sfm-dev/custom").unwrap_err());
        fixture.ignore("*.java\n");
        drop(fixture.root("sfm-dev/custom").unwrap_err());
        fixture.ignore("/platform/minecraft/projections/release-looking/custom/\n");
        fixture.root("sfm-dev/custom").unwrap();
    }

    #[test]
    fn gix_ignore_policy_matches_git_and_does_not_resurrect_deleted_ignore_files() {
        let fixture = Fixture::new();
        let prefix = "platform/minecraft/projections/sfm-dev/custom";
        let paths =
            format!("{prefix}/src/main/java/Example.java\0{prefix}/sfm-projection-ignore-probe\0");
        for rules in [
            "",
            "*.java\n",
            "*.java\n!**/Example.java\n",
            "/platform/minecraft/projections/sfm-dev/custom/\n",
        ] {
            fixture.ignore(rules);
            let native = git_query(
                fixture.temp.path(),
                &["check-ignore", "--no-index", "--stdin", "-z"],
                Some(paths.as_bytes().to_vec()),
            )
            .unwrap();
            assert_eq!(
                fixture.root("sfm-dev/custom").is_ok(),
                native.stdout.is_empty(),
                "{rules:?}"
            );
        }
        assert!(
            git_query(fixture.temp.path(), &["add", "--", ".gitignore"], None)
                .unwrap()
                .status
                .success()
        );
        fs::remove_file(fixture.temp.path().join(".gitignore")).unwrap();
        fixture.root("sfm-dev/custom").unwrap();
        drop(fixture.root("release-looking/custom").unwrap_err());
    }

    #[test]
    fn gix_policy_reads_info_excludes_and_configured_exclude_file() {
        let fixture = Fixture::new();
        let rules = "/platform/minecraft/projections/sfm-dev/custom/\n";
        let info = fixture.temp.path().join(".git/info/exclude");
        fs::write(&info, rules).unwrap();
        drop(fixture.root("sfm-dev/custom").unwrap_err());
        fs::write(info, "").unwrap();
        fixture.root("sfm-dev/custom").unwrap();
        let global = fixture.temp.path().join("configured-ignore");
        fs::write(&global, rules).unwrap();
        assert!(
            git_query(
                fixture.temp.path(),
                &["config", "core.excludesFile", global.to_str().unwrap()],
                None
            )
            .unwrap()
            .status
            .success()
        );
        drop(fixture.root("sfm-dev/custom").unwrap_err());
    }

    #[test]
    fn catalog_layout_unknown_keys_and_non_git_roots_fail_closed() {
        let mut fixture = Fixture::new();
        drop(fixture.root("../escape").unwrap_err());
        drop(fixture.root("unknown").unwrap_err());
        let existing = fixture.catalog.0["sfm-dev/custom"].clone();
        fixture
            .catalog
            .0
            .insert("sfm-dev/custom/child".to_owned(), existing);
        drop(fixture.root("sfm-dev/custom").unwrap_err());
        let not_git = tempfile::tempdir().unwrap();
        drop(
            catalog_projection_root(
                not_git.path(),
                &fixture.catalog,
                "sfm-dev/custom",
                &fixture.files,
            )
            .unwrap_err(),
        );
        assert!(!not_git.path().join("platform").exists());
    }

    #[test]
    fn an_existing_case_alias_or_non_directory_cannot_be_reused() {
        let fixture = Fixture::new();
        let parent = fixture.temp.path().join("platform/minecraft/projections");
        fs::create_dir_all(parent.join("SFM-dev")).unwrap();
        drop(fixture.root("sfm-dev/custom").unwrap_err());
        fs::remove_dir(parent.join("SFM-dev")).unwrap();
        fs::write(parent.join("sfm-dev"), b"not a directory\n").unwrap();
        drop(fixture.root("sfm-dev/custom").unwrap_err());
    }

    #[test]
    fn output_and_core_provenance_validation_precede_policy_queries() {
        let mut fixture = Fixture::new();
        let artifact = fixture.files.values().next().unwrap().clone();
        fixture.files.insert("../escape.java".to_owned(), artifact);
        drop(fixture.root("sfm-dev/custom").unwrap_err());
        let mut fixture = Fixture::new();
        fixture.files.values_mut().next().unwrap().overlay = Some("release-tag".to_owned());
        drop(fixture.root("sfm-dev/custom").unwrap_err());
    }

    #[cfg(unix)]
    #[test]
    fn named_destination_refuses_symlink_ancestors() {
        let fixture = Fixture::new();
        let external = tempfile::tempdir().unwrap();
        fs::create_dir_all(fixture.temp.path().join("platform/minecraft")).unwrap();
        symlink(
            external.path(),
            fixture.temp.path().join("platform/minecraft/projections"),
        )
        .unwrap();
        assert!(fixture.root("sfm-dev/custom").is_err());
        assert!(!external.path().join("sfm-dev").exists());
    }

    #[cfg(windows)]
    #[test]
    fn named_destination_refuses_junction_ancestors() {
        let fixture = Fixture::with_temp(
            tempfile::Builder::new()
                .prefix("sfm named root fixture ")
                .tempdir()
                .unwrap(),
        );
        let external = tempfile::Builder::new()
            .prefix("sfm named root external ")
            .tempdir()
            .unwrap();
        let parent = fixture.temp.path().join("platform/minecraft");
        fs::create_dir_all(&parent).unwrap();
        let junction = parent.join("projections");
        // Pass paths as data, not cmd.exe syntax: nested forward-slash paths
        // are otherwise parsed as switches, and both roots contain spaces.
        let output = Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$testJunctionParent = (Resolve-Path -LiteralPath $env:SFM_TEST_NAMED_JUNCTION_PARENT -ErrorAction Stop).ProviderPath; \
                 $testJunctionTarget = (Resolve-Path -LiteralPath $env:SFM_TEST_NAMED_JUNCTION_TARGET -ErrorAction Stop).ProviderPath; \
                 $testJunctionPath = Join-Path -Path $testJunctionParent -ChildPath 'projections'; \
                 New-Item -ItemType Junction -Path $testJunctionPath -Target $testJunctionTarget -ErrorAction Stop | Out-Null",
            ])
            .env("SFM_TEST_NAMED_JUNCTION_PARENT", &parent)
            .env("SFM_TEST_NAMED_JUNCTION_TARGET", external.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "junction fixture failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let error = fixture.root("sfm-dev/custom").unwrap_err().to_string();
        fs::remove_dir(&junction).unwrap();
        assert!(error.contains("reparse"), "{error}");
        assert!(!external.path().join("sfm-dev").exists());
    }
}
