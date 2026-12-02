// Included in the engine namespace. Exact named Jar admission; dependency
// remapping and legacy launch retain their separate boundaries.

const NAMED_JAR_TOOL_COORDINATE: &str = "net.md-5:SpecialSource:1.11.0:shaded";
const NAMED_JAR_TOOL_HASH: &str = "blake3:f9134682aaae921bcef5a98a75f058145b0bf113";
const NAMED_JAR_MAIN: &str = "net.md_5.specialsource.SpecialSource";
const NAMED_JAR_MAX_CLASSPATH: usize = 256;
const NAMED_JAR_MAX_HELD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const NAMED_JAR_MAX_ARGFILE_BYTES: usize = 1024 * 1024;
const NAMED_JAR_MAX_RECEIPT_BYTES: usize = 2 * 1024 * 1024;
const NAMED_JAR_MAX_TREE_ENTRIES: usize = 32768;
const NAMED_JAR_MAX_TREE_DEPTH: usize = 32;

fn development_source_outputs_allowed(kind: &LoaderToolchainKind, catalog_owned: bool) -> bool {
    catalog_owned
        && matches!(
            kind,
            LoaderToolchainKind::ForgeGradleForge
                | LoaderToolchainKind::ForgeGradleNeoForgeGroup
                | LoaderToolchainKind::NeoGradleUserdev
        )
}

fn validate_named_native_build_target(plan: &BuildPlan, target: BuildTarget) -> eyre::Result<()> {
    if target == BuildTarget::SourceOutputs
        && development_source_outputs_allowed(
            &plan.loader_toolchain.kind,
            plan.identity.is_catalog_owned(),
        )
    {
        return Ok(());
    }
    if target == BuildTarget::Run && plan.identity.is_catalog_owned() {
        return ensure_projection_client_plan(plan);
    }
    require_named_native_target(plan.identity.is_catalog_owned(), target)?;
    Ok(())
}

#[cfg(test)]
mod development_source_output_admission_tests {
    use super::*;

    #[test]
    fn only_catalog_forge_and_neoform_source_outputs_are_admitted() {
        for kind in [
            LoaderToolchainKind::ForgeGradleForge,
            LoaderToolchainKind::ForgeGradleNeoForgeGroup,
            LoaderToolchainKind::NeoGradleUserdev,
        ] {
            assert!(!development_source_outputs_allowed(&kind, false));
            assert!(development_source_outputs_allowed(&kind, true));
        }
    }
}

/// Validate the requested basename before generation or SDK/cache effects.
/// # Errors
/// Returns an error if the requested JAR filename is unsafe or conflicts with an existing output.
pub fn preflight_named_jar_output_name(output_name: Option<&str>) -> eyre::Result<()> {
    if let Some(name) = output_name {
        fresh_jar_output::validate_basename(name)?;
    }
    Ok(())
}

fn require_named_jar_path(path: &Path) -> eyre::Result<&str> {
    let text = require_specialsource_normal_absolute_path(path)?;
    let separator = if cfg!(windows) { ';' } else { ':' };
    eyre::ensure!(
        !text.contains(separator),
        "named Jar path contains a classpath separator"
    );
    Ok(text)
}

fn capture_named_package_hash(path: &Path) -> eyre::Result<ContentHash> {
    capture_named_package_hash_with_empty(path, false)
}

fn capture_named_mixin_hash(path: &Path) -> eyre::Result<ContentHash> {
    capture_named_package_hash_with_empty(path, true)
}

fn capture_named_package_hash_with_empty(
    path: &Path,
    empty_mixin: bool,
) -> eyre::Result<ContentHash> {
    require_named_jar_path(path)?;
    source_projection::checked_path::checked_directory(
        path.parent()
            .ok_or_else(|| eyre::eyre!("named Jar generated input has no parent"))?,
    )?;
    let metadata = fs::symlink_metadata(path)?;
    require_named_regular_file(path, &metadata)?;
    eyre::ensure!(
        (metadata.len() > 0 || empty_mixin) && metadata.len() <= SPECIALSOURCE_LOCAL_FILE_LIMIT,
        "named Jar generated input is empty outside the exact mixin role or exceeds its byte bound"
    );
    let bytes = read_named_authenticated_file(path, SPECIALSOURCE_LOCAL_FILE_LIMIT)?;
    eyre::ensure!(
        !bytes.is_empty() || empty_mixin,
        "named Jar generated input became empty"
    );
    Ok(ContentHash::from_bytes(
        &bytes,
        ContentHashAlgorithm::Blake3,
    ))
}

// Shared lexical spelling only; named owner, path and argv admission remain separate.
struct ProjectPackageInputPaths {
    development_jar: PathBuf,
    reobf_mapping: PathBuf,
    mixin_reobf_mapping: PathBuf,
}

fn project_package_input_paths(
    cache_dir: &Path,
    minecraft_version: &str,
) -> ProjectPackageInputPaths {
    let project = cache_dir.join("project");
    ProjectPackageInputPaths {
        development_jar: project.join("dev.jar"),
        reobf_mapping: cache_dir
            .join("forge")
            .join(minecraft_version)
            .join("mappings")
            .join("official_to_srg.tsrg"),
        mixin_reobf_mapping: project.join("compileJava-mappings.tsrg"),
    }
}

fn named_jar_arguments(
    input: &Path,
    output: &Path,
    official: &Path,
    mixin: &Path,
) -> eyre::Result<Vec<String>> {
    Ok(vec![
        "--in-jar".to_owned(),
        require_named_jar_path(input)?.to_owned(),
        "--out-jar".to_owned(),
        require_named_jar_path(output)?.to_owned(),
        "--srg-in".to_owned(),
        require_named_jar_path(official)?.to_owned(),
        "--srg-in".to_owned(),
        require_named_jar_path(mixin)?.to_owned(),
        "--live".to_owned(),
    ])
}

fn require_named_jar_output_path(project: &Path, path: &Path) -> eyre::Result<()> {
    require_named_jar_path(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("named Jar output has no parent"))?;
    let relative = parent
        .strip_prefix(project)
        .wrap_err("named Jar output escapes its owner")?;
    source_projection::native_project_target::inspect_cache_ancestors(
        project,
        &relative.to_string_lossy().replace('\\', "/"),
    )?;
    match fs::symlink_metadata(path) {
        Ok(metadata) => require_named_regular_file(path, &metadata)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

fn require_named_jar_output_absent(project: &Path, output: &Path) -> eyre::Result<()> {
    require_named_jar_output_path(project, output)?;
    match fs::symlink_metadata(output) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Ok(_) => {
            eyre::bail!("named Jar refuses existing output of any kind; prior evidence is retained");
        }
        Err(error) => Err(error.into()),
    }
}

fn named_package_previous_output_removal_allowed(named: bool) -> bool {
    !named
}

fn copy_named_neoform_package(input: &Path, output: &Path) -> eyre::Result<()> {
    let hash = capture_named_package_hash(input)?;
    let held = ReviewedSpecialSourceFile::read(input, &hash)?;
    require_named_jar_path(output)?;
    let mut source = File::open(input)?;
    let mut destination = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    io::copy(&mut source, &mut destination)?;
    destination.sync_all()?;
    drop(destination);
    held.recheck()?;
    eyre::ensure!(
        capture_named_package_hash(output)? == hash,
        "named NeoForge package copy changed bytes"
    );
    Ok(())
}

enum NamedPackageHeldFile {
    NonEmpty(ReviewedSpecialSourceFile),
    EmptyMixin {
        path: PathBuf,
        held: File,
        identity: file_identity::FileIdentity,
        modified: SystemTime,
        content_hash: ContentHash,
    },
}
impl NamedPackageHeldFile {
    fn read(role: &str, path: &Path, expected: &ContentHash) -> eyre::Result<Self> {
        if role != "package_mixin_reobfuscation" || fs::symlink_metadata(path)?.len() != 0 {
            return Ok(Self::NonEmpty(ReviewedSpecialSourceFile::read(
                path, expected,
            )?));
        }
        require_named_jar_path(path)?;
        source_projection::checked_path::checked_directory(
            path.parent()
                .ok_or_else(|| eyre::eyre!("empty mixin mapping has no parent"))?,
        )?;
        require_named_regular_file(path, &fs::symlink_metadata(path)?)?;
        let held = File::open(path)?;
        let metadata = held.metadata()?;
        require_named_regular_file(path, &metadata)?;
        let identity = file_identity::file_identity(&held)?;
        let modified = metadata.modified()?;
        let content_hash = ContentHash::from_bytes(&[], expected.algorithm);
        let after = held.metadata()?;
        let current = File::open(path)?;
        eyre::ensure!(
            metadata.len() == 0
                && after.len() == 0
                && after.modified()? == modified
                && current.metadata()?.len() == 0
                && file_identity::file_identity(&held)? == identity
                && file_identity::file_identity(&current)? == identity
                && content_hash == *expected,
            "exact empty mixin mapping changed or lost its expected byte identity"
        );
        Ok(Self::EmptyMixin {
            path: path.to_path_buf(),
            held,
            identity,
            modified,
            content_hash,
        })
    }
    fn path(&self) -> &Path {
        match self {
            Self::NonEmpty(file) => &file.path,
            Self::EmptyMixin { path, .. } => path,
        }
    }
    fn content_hash(&self) -> ContentHash {
        match self {
            Self::NonEmpty(file) => file.content_hash,
            Self::EmptyMixin { content_hash, .. } => *content_hash,
        }
    }
    fn bytes(&self) -> u64 {
        match self {
            Self::NonEmpty(file) => file.bytes,
            Self::EmptyMixin { .. } => 0,
        }
    }
    fn recheck(&self) -> eyre::Result<()> {
        match self {
            Self::NonEmpty(file) => file.recheck(),
            Self::EmptyMixin {
                path,
                held,
                identity,
                modified,
                content_hash,
            } => {
                let current = Self::read("package_mixin_reobfuscation", path, content_hash)?;
                let Self::EmptyMixin {
                    identity: current_identity,
                    modified: current_modified,
                    ..
                } = current
                else {
                    eyre::bail!("empty mixin mapping became nonempty");
                };
                eyre::ensure!(
                    current_identity == *identity
                        && current_modified == *modified
                        && held.metadata()?.len() == 0
                        && held.metadata()?.modified()? == *modified
                        && file_identity::file_identity(held)? == *identity,
                    "empty mixin mapping changed before delegation"
                );
                Ok(())
            }
        }
    }
}

struct NamedPackageDiagnosticFile {
    root: PathBuf,
    path: PathBuf,
    held: File,
    identity: file_identity::FileIdentity,
}
impl NamedPackageDiagnosticFile {
    fn create(root: &Path, directory: &Path, role: &str) -> eyre::Result<Self> {
        let (prefix, suffix) = match role {
            "argfile" => ("tool-specialsource-package-", ".java.args"),
            "console_log" => ("console-package-", ".log"),
            _ => { eyre::bail!("unreviewed named Jar diagnostic role"); },
        };
        create_specialsource_diagnostic_directory(root, directory)?;
        let canonical_directory = source_projection::checked_path::checked_directory(directory)?;
        let owner = tempfile::Builder::new()
            .prefix(prefix)
            .suffix(suffix)
            .tempfile_in(&canonical_directory)?;
        let (held, canonical_path) = owner.keep()?;
        let basename = canonical_path
            .file_name()
            .ok_or_else(|| eyre::eyre!("created diagnostic lacks basename"))?;
        let path = directory.join(basename);
        require_named_jar_output_path(root, &path)?;
        let identity = file_identity::file_identity(&held)?;
        eyre::ensure!(
            file_identity::file_identity(&File::open(&canonical_path)?)? == identity
                && file_identity::file_identity(&File::open(&path)?)? == identity,
            "created named Jar diagnostic lost canonical/normal owner identity"
        );
        Ok(Self {
            root: root.to_path_buf(),
            path,
            held,
            identity,
        })
    }
    fn recheck(&self) -> eyre::Result<()> {
        require_named_jar_output_path(&self.root, &self.path)?;
        let current = File::open(&self.path)?;
        eyre::ensure!(
            file_identity::file_identity(&current)? == self.identity
                && file_identity::file_identity(&self.held)? == self.identity,
            "named Jar created diagnostic path identity changed"
        );
        Ok(())
    }
}

struct NamedPackageAdmission {
    files: Vec<(String, NamedPackageHeldFile)>,
    held_locks: Vec<GuardedArtifactReadLock>,
}
impl NamedPackageAdmission {
    fn recheck(&self) -> eyre::Result<()> {
        for (_, file) in &self.files {
            file.recheck()?;
        }
        Ok(())
    }
}

fn require_named_native_target(named: bool, target: BuildTarget) -> eyre::Result<()> {
    eyre::ensure!(
        !named || matches!(target, BuildTarget::Compile | BuildTarget::Jar),
        "catalog-owned native route refuses Run/SourceOutputs; NeoForm/JUnit/launch stay disabled"
    );
    Ok(())
}

fn named_package_cache_reuse_allowed(named: bool) -> bool {
    !named
}

fn require_named_jar_cache_tree(root: &Path) -> eyre::Result<()> {
    require_named_jar_cache_tree_with_bounds(
        root,
        NAMED_JAR_MAX_TREE_ENTRIES,
        NAMED_JAR_MAX_TREE_DEPTH,
    )
}

fn require_named_jar_cache_tree_with_bounds(
    root: &Path,
    max_entries: usize,
    max_depth: usize,
) -> eyre::Result<()> {
    eyre::ensure!(
        max_entries > 0
            && max_entries <= NAMED_JAR_MAX_TREE_ENTRIES
            && max_depth > 0
            && max_depth <= NAMED_JAR_MAX_TREE_DEPTH,
        "invalid named Jar cache scan bound"
    );
    let mut pending = vec![(root.to_path_buf(), 0_usize)];
    let mut entries = 0_usize;
    while let Some((directory, depth)) = pending.pop() {
        source_projection::checked_path::checked_directory(&directory)?;
        eyre::ensure!(
            depth <= max_depth,
            "named Jar cache tree exceeds depth bound"
        );
        for entry in fs::read_dir(&directory)? {
            entries += 1;
            eyre::ensure!(
                entries <= max_entries,
                "named Jar cache tree exceeds entry bound"
            );
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.is_dir() {
                source_projection::checked_path::checked_directory(&path)?;
                pending.push((path, depth + 1));
            } else {
                require_named_regular_file(&path, &metadata)?;
            }
        }
    }
    Ok(())
}

fn require_named_jar_invocation(
    args: &[String],
    input: &Path,
    output: &Path,
    official: &Path,
    mixin: &Path,
) -> eyre::Result<()> {
    eyre::ensure!(
        args == named_jar_arguments(input, output, official, mixin)?,
        "named Jar refuses changed effect argv"
    );
    Ok(())
}

fn require_named_generated_jar(allowed: &BTreeSet<PathBuf>, path: &Path) -> eyre::Result<()> {
    eyre::ensure!(
        allowed.contains(path),
        "named Jar refuses undeclared generated classpath JAR"
    );
    Ok(())
}

fn insert_named_jar_pin(
    pins: &mut BTreeMap<PathBuf, ContentHash>,
    path: PathBuf,
    hash: ContentHash,
) -> eyre::Result<()> {
    if let Some(existing) = pins.insert(path, hash) {
        eyre::ensure!(
            existing == hash,
            "named Jar has conflicting byte pins for one path"
        );
    }
    Ok(())
}

fn existing_named_candidate(project: &Path, output: &Path) -> eyre::Result<bool> {
    require_named_jar_output_path(project, output)?;
    match fs::symlink_metadata(output) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let receipt = output.with_added_extension("sfm-release.json");
            require_named_jar_output_absent(project, &receipt)?;
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

fn prepare_fresh_jar_output(
    plan: &BuildPlan,
) -> eyre::Result<Option<fresh_jar_output::FreshJarOutput>> {
    if plan.output_name.is_none() {
        return Ok(None);
    }
    eyre::ensure!(
        selected_project_jar_output(plan)? == plan.rust_output_jar,
        "fresh Jar final differs from its selected output name"
    );
    fresh_jar_output::FreshJarOutput::prepare(&plan.minecraft_dir, &plan.rust_output_jar).map(Some)
}

fn selected_project_jar_output(plan: &BuildPlan) -> eyre::Result<PathBuf> {
    let default_output = rust_output_jar_path(
        &plan.minecraft_dir,
        required_property(&plan.properties, "mod_name")?,
        plan.minecraft_version.as_str(),
        required_property(&plan.properties, "mod_version")?,
    );
    match plan.output_name.as_deref() {
        Some(name) => fresh_jar_output::resolve(
            &plan.minecraft_dir,
            name,
            &default_output,
            &plan.gradle_output_jar,
        ),
        None => Ok(default_output),
    }
}

fn project_package_writer_output<'a>(
    plan: &'a BuildPlan,
    fresh: Option<&'a fresh_jar_output::FreshJarOutput>,
) -> eyre::Result<&'a Path> {
    match (plan.output_name.as_ref(), fresh) {
        (None, None) => Ok(&plan.rust_output_jar),
        (Some(_), Some(output)) => {
            eyre::ensure!(
                output.path() == plan.rust_output_jar,
                "fresh Jar output authority changed"
            );
            output.recheck_absent()?;
            output.private_output_path()
        }
        _ => { eyre::bail!("fresh Jar writer lost its output admission"); },
    }
}

fn require_named_package_writer_absent(
    plan: &BuildPlan,
    writer: &Path,
    fresh: Option<&fresh_jar_output::FreshJarOutput>,
) -> eyre::Result<()> {
    eyre::ensure!(
        writer == project_package_writer_output(plan, fresh)?,
        "named Jar writer authority changed"
    );
    if fresh.is_some() {
        // The private SpecialSource output belongs to the selected shared
        // cache. Its create-only final publication remains projection-owned.
        require_named_jar_output_absent(&plan.cache_dir, writer)?;
        require_named_jar_output_absent(&plan.minecraft_dir, &plan.rust_output_jar)
    } else {
        require_named_jar_output_absent(&plan.minecraft_dir, writer)
    }
}
fn require_named_package_work_tree(cache_dir: &Path, relative: &str) -> eyre::Result<()> {
    eyre::ensure!(
        matches!(
            relative,
            "project/classes" | "project/resources" | "project/staged-resources"
        ),
        "named Jar work path is not a declared mutable project directory"
    );
    // Derived preparation belongs to the selected shared cache root. The
    // final JAR is still checked separately against the projection owner.
    source_projection::native_project_target::inspect_cache_ancestors(cache_dir, relative)?;
    let path = cache_dir.join(relative);
    if path.exists() {
        require_named_jar_cache_tree(&path)?;
    }
    Ok(())
}


#[derive(Clone, Debug, Facet)]
struct NamedPackageInputWitness {
    role: String,
    path: String,
    content_hash: String,
    bytes: u64,
    empty: bool,
}
#[derive(Clone, Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Stable receipt fields record independent diagnostic retention, child creation and cancellation facts."
)]
struct NamedPackageLaunchReceipt {
    schema: String,
    mode: String,
    phase: String,
    projection_key: String,
    context_identity: String,
    preparation_identity: String,
    recipe_id: String,
    source_lock_sha256: String,
    sdk_identity: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    java_trust_sha256: Option<String>,
    cache_identity: String,
    classpath_entries: usize,
    exact_jar_arguments: Vec<String>,
    compilation: String,
    application_execution: String,
    runtime_compatibility: String,
    java_executable: String,
    tool_coordinate: String,
    tool_content_hash: String,
    main_class: String,
    inputs: Vec<NamedPackageInputWitness>,
    output_jar: String,
    output_content_hash: Option<String>,
    output_bytes: Option<u64>,
    diagnostic_cwd: String,
    launch_cwd: String,
    launch_cwd_utf16_units: usize,
    scratch_kept: bool,
    diagnostics_kept: bool,
    original_argfile: String,
    transport_argfile: String,
    console_log: String,
    argfile_bytes: usize,
    argfile_sha256: String,
    child_created: bool,
    child_pid: Option<u32>,
    io_error_kind: Option<String>,
    raw_os_error: Option<i32>,
    child_status: Option<String>,
    cancelled: bool,
}
impl NamedPackageLaunchReceipt {
    #[expect(
        clippy::too_many_arguments,
        reason = "Receipt retains exact ownership, held inputs and both retained diagnostic outputs."
    )]
    fn prepared(
        context: &ExecutionContext<'_>,
        files: &[(String, NamedPackageHeldFile)],
        diagnostic: &Path,
        scratch: &Path,
        original: &Path,
        transport: &Path,
        log: &Path,
        bytes: &[u8],
        writer_output: &Path,
    ) -> eyre::Result<Self> {
        let (project, target) = context
            .plan
            .catalog_owner()
            .ok_or_else(|| eyre::eyre!("missing catalog Jar owner"))?;
        let paths = context.selected_package_input_paths()?;
        Ok(Self {
            schema: "sfm:named_jar_specialsource_launch@1".to_owned(),
            mode: "project_jar_two_mappings_live".to_owned(),
            phase: "prepared".to_owned(),
            projection_key: project.receipt().projection_key.clone(),
            context_identity: project.receipt().context_identity.clone(),
            preparation_identity: target.cache_identity.clone(),
            recipe_id: target.receipt.dependency_profile.clone(),
            source_lock_sha256: target.receipt.lockfile_sha256.clone(),
            sdk_identity: context.plan.java.cache_identity(),
            java_trust_sha256: None,
            cache_identity: context.plan.cache_dir.display().to_string(),
            classpath_entries: files
                .iter()
                .filter(|(role, _)| role == "live_classpath")
                .count(),
            exact_jar_arguments: named_jar_arguments(
                &paths.development_jar,
                writer_output,
                &paths.reobf_mapping,
                &paths.mixin_reobf_mapping,
            )?,
            compilation: "completed_or_valid_compile_cache".to_owned(),
            application_execution: "not_performed".to_owned(),
            runtime_compatibility: "not_performed".to_owned(),
            java_executable: require_named_jar_path(&context.plan.java.executable)?.to_owned(),
            tool_coordinate: NAMED_JAR_TOOL_COORDINATE.to_owned(),
            tool_content_hash: NAMED_JAR_TOOL_HASH.to_owned(),
            main_class: NAMED_JAR_MAIN.to_owned(),
            inputs: files
                .iter()
                .map(|(role, file)| {
                    Ok(NamedPackageInputWitness {
                        role: role.clone(),
                        path: require_named_jar_path(file.path())?.to_owned(),
                        content_hash: file.content_hash().to_string(),
                        bytes: file.bytes(),
                        empty: file.bytes() == 0,
                    })
                })
                .collect::<eyre::Result<Vec<_>>>()?,
            output_jar: require_named_jar_path(writer_output)?.to_owned(),
            output_content_hash: None,
            output_bytes: None,
            diagnostic_cwd: require_named_jar_path(diagnostic)?.to_owned(),
            launch_cwd: require_named_jar_path(scratch)?.to_owned(),
            launch_cwd_utf16_units: specialsource_path_utf16_units(scratch)?,
            scratch_kept: true,
            diagnostics_kept: true,
            original_argfile: require_named_jar_path(original)?.to_owned(),
            transport_argfile: require_named_jar_path(transport)?.to_owned(),
            console_log: require_named_jar_path(log)?.to_owned(),
            argfile_bytes: bytes.len(),
            argfile_sha256: source_projection::provenance::sha256(bytes),
            child_created: false,
            child_pid: None,
            io_error_kind: None,
            raw_os_error: None,
            child_status: None,
            cancelled: false,
        })
    }
    fn observe(&mut self, report: &ProcessSpawnReport) {
        if report.child_pid.is_some() {
            "child_created"
        } else {
            "spawn_failed"
        }
        .clone_into(&mut self.phase);
        self.child_created = report.child_pid.is_some();
        self.child_pid = report.child_pid;
        self.io_error_kind.clone_from(&report.io_error_kind);
        self.raw_os_error = report.raw_os_error;
    }
    fn persist(&self) -> eyre::Result<PathBuf> {
        let directory =
            source_projection::checked_path::checked_directory(Path::new(&self.diagnostic_cwd))?;
        let encoded = facet_json::to_string_pretty(self)?;
        eyre::ensure!(
            encoded.len() <= NAMED_JAR_MAX_RECEIPT_BYTES,
            "named Jar receipt exceeds byte bound"
        );
        let owner = tempfile::Builder::new()
            .prefix("sfm-named-package-launch-")
            .suffix(".json")
            .tempfile_in(directory)?;
        let (mut file, path) = owner.keep()?;
        file.write_all(encoded.as_bytes())?;
        file.sync_all()?;
        Ok(path)
    }
    fn persist_secondary(&self) -> Option<eyre::Report> {
        self.persist().err().inspect(|error| {
            tracing::error!(phase = %self.phase, error = %error, "named_package_receipt_write_failed");
        })
    }
}

#[cfg(test)]
include!("engine_named_jar_tests.rs");

#[cfg(test)]
mod named_jar_shared_cache_path_tests {
    use super::*;

    #[test]
    fn preparation_under_shared_cache_is_independent_of_projection_directory() {
        let fixture = tempfile::tempdir().unwrap();
        let cache = fixture.path().join("sfm-toolchain-data/projects/key");
        let classes = cache.join("project/classes");
        fs::create_dir_all(&classes).unwrap();
        fs::write(classes.join("Example.class"), b"class bytes").unwrap();
        require_named_package_work_tree(&cache, "project/classes").unwrap();
        require_named_package_work_tree(&cache, "project/resources").unwrap();
        let shared_input = cache.join("project/development.jar");
        require_named_jar_output_path(&cache, &shared_input).unwrap();
        let projection = fixture.path().join("platform/minecraft/projections/plain");
        fs::create_dir_all(&projection).unwrap();
        assert!(require_named_jar_output_path(&projection, &shared_input).is_err());
    }

    #[test]
    fn undeclared_mutable_work_path_is_rejected() {
        let fixture = tempfile::tempdir().unwrap();
        let error = require_named_package_work_tree(fixture.path(), "../outside").unwrap_err();
        assert!(
            error
                .to_string()
                .contains("not a declared mutable project directory")
        );
    }
}
