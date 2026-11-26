//! Owned data layout for historical `JUnit` filesystem fixtures.
//! Selected source bytes remain test data, never new product dependencies.
use super::BuildPlan;
use crate::cancellation::CancellationToken;
use crate::jar_build::build_snapshot_receipt::checked_descendant;
use crate::jar_build::build_snapshot_receipt::ensure_owned_directory;
use crate::jar_build::build_snapshot_receipt::read_bounded;
use crate::jar_build::nfrt_preparation_phase::NfrtPreparationPhase;
use crate::source_projection;
use crate::source_projection::candidate_lock::checked_directory;
use crate::source_projection::candidate_lock::is_reparse;
use crate::source_projection::provenance::sha256;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 32_768;
const MANIFEST: &str = "fixture-inputs.json";
const GENERATED: &str = "build/generated-src/antlr/main";

#[derive(Clone, Debug, Eq, PartialEq, Facet)]
struct Entry {
    bytes: u64,
    sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Facet)]
struct Manifest {
    schema: String,
    source_owner_sha256: String,
    generated_source_present: bool,
    directories: BTreeSet<String>,
    files: BTreeMap<String, Entry>,
}

#[derive(Default)]
struct FixtureObservation {
    #[cfg(windows)]
    ancestors: source_projection::core_input_leases::DirectoryLeases,
    #[cfg(any(windows, target_os = "linux"))]
    trees: Vec<source_projection::release_input_observation::ReleaseInputObservation>,
    #[cfg(windows)]
    held_files: Vec<fs::File>,
    absent: Vec<PathBuf>,
}

impl FixtureObservation {
    #[cfg(any(windows, target_os = "linux"))]
    fn observe_tree(&mut self, root: &Path) -> Result<()> {
        #[cfg(windows)]
        self.ancestors.prepare(root, MANIFEST)?;
        self.trees.push(
            source_projection::release_input_observation::ReleaseInputObservation::begin_tree(
                root,
            )?,
        );
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn observe_entry(&self, path: &Path, directory: bool) -> Result<()> {
        // The caller enumerates one tree at a time, registering each entry
        // before reading it. Windows already observes the entire subtree.
        if let Some(tree) = self.trees.last() {
            tree.entry(path, directory)?;
        }
        Ok(())
    }

    fn read(&mut self, file: fs::File) -> Result<Vec<u8>> {
        let metadata = file.metadata()?;
        ensure!(
            metadata.is_file() && !is_reparse(&metadata) && metadata.len() <= MAX_FILE,
            "JUnit fixture input is not a bounded regular file"
        );
        let mut bytes = Vec::with_capacity(usize::try_from(metadata.len())?);
        (&file).take(MAX_FILE + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 == metadata.len(),
            "JUnit fixture file changed while being read"
        );
        #[cfg(windows)]
        self.held_files.push(file);
        Ok(bytes)
    }

    fn check(&self) -> Result<()> {
        #[cfg(any(windows, target_os = "linux"))]
        for tree in &self.trees {
            tree.check()?;
        }
        for path in &self.absent {
            let result = fs::symlink_metadata(path);
            ensure!(
                matches!(result, Err(ref error) if error.kind() == ErrorKind::NotFound),
                "previously absent JUnit fixture input appeared: {}",
                path.display()
            );
            for parent in path.ancestors().skip(1) {
                match fs::symlink_metadata(parent) {
                    Err(error) if error.kind() == ErrorKind::NotFound => continue,
                    result => {
                        result?;
                        checked_directory(parent)?;
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}

struct Snapshot {
    sources: FixtureObservation,
    manifest: Manifest,
    payload: BTreeMap<String, Vec<u8>>,
    total: u64,
}

impl Snapshot {
    fn new(owner: String) -> Self {
        Self {
            sources: FixtureObservation::default(),
            manifest: Manifest {
                // The external logging launch contract must not reuse a failed
                // v1 fixture containing relative JVM log output.
                schema: "sfm:junit_fixture_snapshot@2".to_owned(),
                source_owner_sha256: owner,
                generated_source_present: false,
                directories: BTreeSet::new(),
                files: BTreeMap::new(),
            },
            payload: BTreeMap::new(),
            total: 0,
        }
    }

    fn directory(&mut self, relative: &str) -> Result<()> {
        let mut path = Some(Path::new(relative));
        while let Some(current) = path.filter(|path| !path.as_os_str().is_empty()) {
            self.manifest.directories.insert(portable(current)?);
            path = current.parent();
        }
        ensure!(
            self.manifest.directories.len() + self.payload.len() <= MAX_ENTRIES,
            "JUnit fixture entry budget exceeded"
        );
        Ok(())
    }

    fn file(&mut self, relative: &str, bytes: Vec<u8>) -> Result<()> {
        let digest = sha256(&bytes);
        self.file_with_identity(relative, bytes, digest)
    }

    fn file_with_identity(&mut self, relative: &str, bytes: Vec<u8>, digest: String) -> Result<()> {
        ensure!(
            bytes.len() as u64 <= MAX_FILE,
            "JUnit fixture input exceeds the single-file bound"
        );
        self.total = self
            .total
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| eyre::eyre!("JUnit fixture byte count overflow"))?;
        ensure!(
            self.total <= MAX_TOTAL,
            "JUnit fixture total byte budget exceeded"
        );
        let parent = Path::new(relative)
            .parent()
            .ok_or_else(|| eyre::eyre!("JUnit fixture input lacks a parent"))?;
        self.directory(&portable(parent)?)?;
        let entry = Entry {
            bytes: bytes.len() as u64,
            sha256: digest,
        };
        ensure!(
            self.manifest
                .files
                .insert(relative.to_owned(), entry)
                .is_none(),
            "Duplicate JUnit fixture output"
        );
        self.payload.insert(relative.to_owned(), bytes);
        ensure!(
            self.manifest.directories.len() + self.payload.len() <= MAX_ENTRIES,
            "JUnit fixture entry budget exceeded"
        );
        Ok(())
    }

    fn tree(
        &mut self,
        source: &Path,
        prefix: &str,
        required: bool,
        cancel: &CancellationToken,
    ) -> Result<bool> {
        match fs::symlink_metadata(source) {
            Err(error) if error.kind() == ErrorKind::NotFound && !required => {
                self.sources.absent.push(source.to_owned());
                self.sources.check()?;
                return Ok(false);
            }
            result => {
                result?;
            }
        }
        let source = checked_directory(source)?;
        #[cfg(any(windows, target_os = "linux"))]
        self.sources.observe_tree(&source)?;
        self.directory(prefix)?;
        for entry in walkdir::WalkDir::new(&source)
            .follow_links(false)
            .min_depth(1)
            .max_depth(129)
            .sort_by_file_name()
        {
            cancel.bail_if_cancelled()?;
            let entry = entry?;
            ensure!(
                entry.depth() <= 128,
                "JUnit fixture source nesting budget exceeded"
            );
            let metadata = fs::symlink_metadata(entry.path())?;
            ensure!(
                !is_reparse(&metadata),
                "JUnit fixture source contains a link or reparse point"
            );
            #[cfg(target_os = "linux")]
            self.sources
                .observe_entry(entry.path(), metadata.is_dir())?;
            let relative = format!(
                "{prefix}/{}",
                portable(entry.path().strip_prefix(&source)?)?
            );
            if metadata.is_dir() {
                self.directory(&relative)?;
            } else {
                ensure!(
                    metadata.is_file(),
                    "JUnit fixture source is not a regular file"
                );
                let bytes =
                    self.sources
                        .read(crate::jar_build::build_snapshot_receipt::open_read(
                            entry.path(),
                        )?)?;
                self.file(&relative, bytes)?;
            }
        }
        Ok(true)
    }

    fn selected_directories(&mut self, project: &Path, cancel: &CancellationToken) -> Result<()> {
        let source = checked_directory(&project.join("src"))?;
        self.directory("src")?;
        for entry in walkdir::WalkDir::new(&source)
            .follow_links(false)
            .min_depth(1)
            .max_depth(129)
            .sort_by_file_name()
        {
            cancel.bail_if_cancelled()?;
            let entry = entry?;
            ensure!(
                entry.depth() <= 128,
                "JUnit selected source nesting budget exceeded"
            );
            let metadata = fs::symlink_metadata(entry.path())?;
            ensure!(
                !is_reparse(&metadata),
                "JUnit selected source directory contains a link"
            );
            #[cfg(target_os = "linux")]
            self.sources
                .observe_entry(entry.path(), metadata.is_dir())?;
            let relative = format!("src/{}", portable(entry.path().strip_prefix(&source)?)?);
            if metadata.is_dir() {
                self.directory(&relative)?;
            } else {
                ensure!(
                    metadata.is_file() && self.payload.contains_key(&relative),
                    "JUnit fixture encountered an unselected source file"
                );
            }
        }
        Ok(())
    }

    fn validate(&self, owner: &Path) -> Result<String> {
        let mut names = BTreeSet::new();
        for relative in self
            .manifest
            .directories
            .iter()
            .chain(self.manifest.files.keys())
        {
            ensure!(
                !relative.contains('\\'),
                "JUnit fixture paths must use portable separators"
            );
            checked_descendant(owner, &owner.join(relative))?;
            ensure!(
                names.insert(relative.to_ascii_lowercase()),
                "JUnit fixture contains a file/directory or case alias"
            );
        }
        let text = facet_json::to_string(&self.manifest)?;
        ensure!(
            text.len() as u64 <= MAX_FILE,
            "JUnit fixture manifest exceeds its bound"
        );
        Ok(text)
    }
}

fn portable(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .ok_or_else(|| eyre::eyre!("JUnit fixture path must be Unicode"))?;
    #[cfg(not(windows))]
    ensure!(
        !text.contains('\\'),
        "JUnit fixture path contains a nonportable backslash"
    );
    Ok(text.replace('\\', "/"))
}

fn selected(plan: &BuildPlan) -> bool {
    let key = plan.target_label();
    let version = key
        .strip_prefix("sfm-4.34.0/mc-")
        .or_else(|| key.strip_prefix("sfm-4.35.0/mc-"));
    version.is_some_and(|version| {
        source_projection::projection_definition::SUPPORTED_TARGETS
            .iter()
            .any(|(target, _)| *target == version)
    }) && plan.named_project().is_some_and(|project| {
        project.project().receipt().environment
            == source_projection::projection_environment::ProjectionEnvironment::Release
    })
}

fn capture(plan: &BuildPlan, cancel: &CancellationToken) -> Result<Snapshot> {
    let mut phase = NfrtPreparationPhase::start("junit.fixture_source_capture");
    cancel.bail_if_cancelled()?;
    let project = plan
        .named_project()
        .ok_or_else(|| eyre::eyre!("JUnit fixture requires its retained catalog owner"))?
        .project();
    let mut snapshot = Snapshot::new(project.ownership_identity()?);
    if let Some(observation) = project.release_input_observation() {
        observation?;
    } else {
        plan.recheck_named_inputs()?;
        #[cfg(any(windows, target_os = "linux"))]
        snapshot
            .sources
            .observe_tree(&checked_directory(&project.project_root().join("src"))?)?;
    }
    for input in project.retained_selected_inputs()? {
        cancel.bail_if_cancelled()?;
        if input.output_path().starts_with("src/") {
            snapshot.file_with_identity(
                input.output_path(),
                input.output_bytes().to_vec(),
                input.output_sha256().to_owned(),
            )?;
        }
    }
    ensure!(
        snapshot
            .payload
            .keys()
            .any(|path| path.starts_with("src/main/java/")),
        "JUnit fixture has no selected main source tree"
    );
    snapshot.selected_directories(project.project_root(), cancel)?;
    snapshot.tree(
        &project.repo_root().join("examples"),
        "examples",
        true,
        cancel,
    )?;
    snapshot.manifest.generated_source_present = snapshot.tree(
        &project.project_root().join(GENERATED),
        GENERATED,
        false,
        cancel,
    )?;
    snapshot.sources.check()?;
    plan.recheck_named_inputs()?;
    phase.work(snapshot.manifest.files.len() as u64, snapshot.total);
    phase.success();
    Ok(snapshot)
}

#[derive(Facet)]
struct Pointer {
    schema: String,
    directory: String,
    manifest_sha256: String,
}

pub(super) struct JunitFixture {
    sources: FixtureObservation,
    outputs: FixtureObservation,
    owner_identity: String,
    root: PathBuf,
    #[cfg(any(test, not(any(windows, target_os = "linux"))))]
    manifest: String,
    identity: String,
}

impl JunitFixture {
    pub(super) fn prepare(plan: &BuildPlan, cancel: &CancellationToken) -> Result<Option<Self>> {
        if !selected(plan) {
            return Ok(None);
        }
        let snapshot = capture(plan, cancel)?;
        let mut fixture = publish(
            plan.cache_owner.as_deref(),
            &plan.cache_dir,
            &snapshot,
            cancel,
        )?;
        fixture.sources = snapshot.sources;
        fixture.recheck(plan, cancel)?;
        Ok(Some(fixture))
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }
    pub(super) fn identity(&self) -> &str {
        &self.identity
    }

    pub(super) fn recheck(&self, plan: &BuildPlan, cancel: &CancellationToken) -> Result<()> {
        ensure!(selected(plan), "JUnit fixture owner scope changed");
        cancel.bail_if_cancelled()?;
        plan.recheck_named_inputs()?;
        let project = plan
            .named_project()
            .ok_or_else(|| eyre::eyre!("JUnit fixture lost its selected project"))?
            .project();
        ensure!(
            project.ownership_identity()? == self.owner_identity,
            "JUnit fixture source owner changed"
        );
        self.sources.check()?;
        self.outputs.check()?;
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let current = capture(plan, cancel)?;
            ensure!(
                current.validate(plan.repository_root())? == self.manifest,
                "JUnit fixture source inputs changed"
            );
            verify(&self.root, &current.manifest, &self.manifest, cancel)?;
        }
        Ok(())
    }
}

fn write_new(owner: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    checked_descendant(owner, path)?;
    ensure_owned_directory(
        owner,
        path.parent()
            .ok_or_else(|| eyre::eyre!("JUnit fixture destination lacks parent"))?,
    )?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn publish(
    cache_owner: Option<&super::native_cache_root::NativeCacheRoot>,
    cache: &Path,
    snapshot: &Snapshot,
    cancel: &CancellationToken,
) -> Result<JunitFixture> {
    // Match native cache ownership's canonical Win32 spelling after rejecting
    // every reparse ancestor; Java also consumes this directory as its CWD.
    let cache = dunce::canonicalize(checked_directory(cache)?)?;
    let manifest = snapshot.validate(&cache)?;
    let identity = sha256(manifest.as_bytes());
    let root = cache.join("junit-fixtures");
    ensure_owned_directory(&cache, &root)?;
    let name = format!("input-{}.json", identity.trim_start_matches("sha256:"));
    let legacy_index = root.join(&name);
    let _lock = super::acquire_artifact_path_lock_cancellable(cache_owner, &legacy_index, cancel)?;
    let indexes = root.join("indexes");
    let index = if legacy_index.try_exists()? {
        legacy_index
    } else {
        ensure_owned_directory(&root, &indexes)?;
        indexes.join(name)
    };
    let (directory, outputs) = if index.exists() {
        let pointer: Pointer = facet_json::from_slice(&read_bounded(&index, MAX_FILE)?)?;
        ensure!(
            pointer.schema == "sfm:junit_fixture_index@1"
                && pointer.manifest_sha256 == identity
                && pointer.directory.starts_with("fixture-")
                && !pointer.directory.contains(['/', '\\']),
            "JUnit fixture index differs from its selected inputs"
        );
        checked_descendant(&root, &root.join(&pointer.directory))?;
        let directory = root.join(pointer.directory);
        let outputs = verify(&directory, &snapshot.manifest, &manifest, cancel)?;
        (directory, outputs)
    } else {
        let staging = tempfile::Builder::new()
            .prefix("fixture-")
            .tempdir_in(&root)?;
        for directory in &snapshot.manifest.directories {
            cancel.bail_if_cancelled()?;
            ensure_owned_directory(staging.path(), &staging.path().join(directory))?;
        }
        for (relative, bytes) in &snapshot.payload {
            cancel.bail_if_cancelled()?;
            write_new(staging.path(), &staging.path().join(relative), bytes)?;
        }
        write_new(
            staging.path(),
            &staging.path().join(MANIFEST),
            manifest.as_bytes(),
        )?;
        let outputs = verify(staging.path(), &snapshot.manifest, &manifest, cancel)?;
        let directory = staging.keep();
        let pointer = Pointer {
            schema: "sfm:junit_fixture_index@1".to_owned(),
            directory: directory
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or_else(|| eyre::eyre!("JUnit fixture directory is not Unicode"))?
                .to_owned(),
            manifest_sha256: identity.clone(),
        };
        let pointer = facet_json::to_string(&pointer)?;
        // Publish in a sibling directory so the verified fixture's Windows ancestry
        // leases can stay held throughout the atomic rename.
        let mut pending = tempfile::NamedTempFile::new_in(&indexes)?;
        pending.write_all(pointer.as_bytes())?;
        pending.as_file().sync_all()?;
        pending
            .persist_noclobber(&index)
            .map_err(|error| error.error)?;
        (directory, outputs)
    };
    outputs.check()?;
    Ok(JunitFixture {
        sources: FixtureObservation::default(),
        outputs,
        owner_identity: snapshot.manifest.source_owner_sha256.clone(),
        root: directory,
        #[cfg(any(test, not(any(windows, target_os = "linux"))))]
        manifest,
        identity,
    })
}

fn verify(
    root: &Path,
    manifest: &Manifest,
    text: &str,
    cancel: &CancellationToken,
) -> Result<FixtureObservation> {
    let mut phase = NfrtPreparationPhase::start("junit.fixture_output_admission");
    let root = checked_directory(root)?;
    let mut observation = FixtureObservation::default();
    #[cfg(windows)]
    {
        observation.ancestors.prepare(&root, MANIFEST)?;
        observation.trees.push(source_projection::release_input_observation::ReleaseInputObservation::begin_held_output_tree(&root)?);
    }
    #[cfg(target_os = "linux")]
    observation.observe_tree(&root)?;
    let mut saw_manifest = false;
    let mut files = BTreeSet::new();
    let mut directories = BTreeSet::new();
    for entry in walkdir::WalkDir::new(&root)
        .follow_links(false)
        .min_depth(1)
        .max_depth(129)
        .sort_by_file_name()
    {
        cancel.bail_if_cancelled()?;
        let entry = entry?;
        ensure!(
            entry.depth() <= 128,
            "JUnit fixture output nesting budget exceeded"
        );
        let metadata = fs::symlink_metadata(entry.path())?;
        ensure!(
            !is_reparse(&metadata),
            "JUnit fixture output contains a link or reparse point"
        );
        #[cfg(target_os = "linux")]
        observation.observe_entry(entry.path(), metadata.is_dir())?;
        let relative = portable(entry.path().strip_prefix(&root)?)?;
        ensure!(
            files.len() + directories.len() <= MAX_ENTRIES,
            "JUnit fixture output entry budget exceeded"
        );
        if metadata.is_dir() {
            ensure!(
                manifest.directories.contains(&relative),
                "JUnit fixture contains an unexpected directory"
            );
            directories.insert(relative);
        } else if relative == MANIFEST {
            ensure!(
                metadata.is_file(),
                "JUnit fixture manifest is not a regular file"
            );
            ensure!(
                observation.read(super::project_compilation_cache::open_read(entry.path())?)?
                    == text.as_bytes(),
                "JUnit fixture manifest changed"
            );
            saw_manifest = true;
        } else {
            let expected = manifest
                .files
                .get(&relative)
                .ok_or_else(|| eyre::eyre!("JUnit fixture contains an unexpected file"))?;
            let bytes =
                observation.read(super::project_compilation_cache::open_read(entry.path())?)?;
            ensure!(
                bytes.len() as u64 == expected.bytes && sha256(&bytes) == expected.sha256,
                "JUnit fixture output bytes changed"
            );
            files.insert(relative);
        }
    }
    ensure!(
        saw_manifest && files.len() == manifest.files.len() && directories == manifest.directories,
        "JUnit fixture output membership changed"
    );
    observation.check()?;
    phase.work(
        files.len() as u64,
        manifest.files.values().map(|file| file.bytes).sum(),
    );
    phase.success();
    Ok(observation)
}

#[derive(Facet)]
struct WorkingDirectory {
    schema: String,
    directory: String,
    fixture_snapshot_sha256: Option<String>,
    logging: Option<super::junit_logging::LoggingIdentity>,
}

pub(super) fn write_working_directory_record(
    cache: &Path,
    path: &Path,
    directory: &Path,
    fixture: Option<&JunitFixture>,
    logging: Option<&super::junit_logging::JunitLogging>,
) -> Result<String> {
    if let Some(logging) = logging {
        logging.recheck()?;
    }
    let record = WorkingDirectory {
        schema: "sfm:junit_working_directory@2".to_owned(),
        directory: directory
            .to_str()
            .ok_or_else(|| eyre::eyre!("JUnit working directory is not Unicode"))?
            .to_owned(),
        fixture_snapshot_sha256: fixture.map(|fixture| fixture.identity().to_owned()),
        logging: logging.map(|logging| logging.identity().clone()),
    };
    let contents = facet_json::to_string(&record)?;
    super::project_compilation_cache::write_record(cache, path, contents.as_bytes())?;
    Ok(sha256(contents.as_bytes()))
}

#[cfg(test)]
#[path = "junit_fixture_tests.rs"]
mod tests;
