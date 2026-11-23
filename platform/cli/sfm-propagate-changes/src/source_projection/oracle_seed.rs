//! Reviewed, create-only authoring from pinned release blobs.
//!
//! Preview checks every required context. It never imports a historical tree
//! into production or invents feature ownership to hide an ambiguous witness.

use super::candidate_lock::checked_directory;
use super::core_catalog::CoreCatalog;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::MAX_CORE_FILE_BYTES;
use super::core_inputs::discover_core_source_files;
use super::core_inputs::render_core_input;
use super::core_inputs::select_core_inputs;
use super::oracle::ORACLES_PATH;
use super::oracle::in_scope;
use super::oracle::parse_bindings;
use super::oracle::read_bounded;
use super::oracle_compare::compare_project_bytes;
use super::oracle_git::OracleGitRepository;
use super::projection_definition::SUPPORTED_TARGETS;
use super::projection_name::ProjectionName;
use super::provenance::sha256;
use crate::cancellation::CancellationToken;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::io::Write as _;
use std::iter::once;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::path::PathBuf;
use std::str::from_utf8;

const MAX_OUTPUTS: usize = 8;

/// Additional outputs must be present alongside the primary file in the pinned releases.
#[derive(Clone, Debug)]
pub struct OracleSeedRequest<'a> {
    pub projection: &'a str,
    pub file: &'a str,
    pub input: Option<&'a str>,
    pub output_aliases: &'a [String],
    pub apply: bool,
    pub reviewed_plan_identity: Option<&'a str>,
}

#[derive(Clone, Debug, Facet)]
pub struct OracleSeedWitness {
    pub projection: String,
    pub target_id: String,
    pub reference: String,
    pub commit: String,
    pub present: bool,
}

#[derive(Debug, Facet)]
pub struct OracleSeedReport {
    pub schema: String,
    pub operation: String,
    pub plan_identity: String,
    pub writes_performed: bool,
    pub projection: String,
    pub input: String,
    pub outputs: Vec<String>,
    pub targets: Vec<String>,
    pub oracle_commit: String,
    pub oracle_blob: String,
    pub oracle_mode: u32,
    pub source_identity: String,
    pub source_bytes: usize,
    pub binding_identity: String,
    pub catalog_identity: String,
    pub feature_registry_identity: String,
    pub source_inventory_identity: String,
    pub authored_template_identity: String,
    pub witnesses: Vec<OracleSeedWitness>,
}

/// Preview a missing core input and its explicit membership rules. Apply requires
/// the identity returned by a reviewed preview and never overwrites a core input.
/// The initial authoring path supports shared bytes with proven target membership;
/// differing content or release/dev membership needs a reviewed conditional draft.
///
/// # Errors
/// Rejects non-release witnesses, ambiguous ownership/content, existing inputs or
/// rules, stale plans, invalid full-matrix selection, unsafe paths and failed I/O.
#[expect(
    clippy::too_many_lines,
    reason = "One bounded preflight keeps every authoring condition before the first write"
)]
pub fn seed_missing(
    repo_root: &Path,
    invocation_dir: &Path,
    request: &OracleSeedRequest<'_>,
    cancellation: &CancellationToken,
) -> Result<OracleSeedReport> {
    cancellation.bail_if_cancelled()?;
    let catalog = CoreCatalog::load(repo_root, invocation_dir)?;
    let binding_bytes = read_bounded(&catalog.repo_root, ORACLES_PATH, 1024 * 1024)?;
    let bindings = parse_bindings(&binding_bytes)?;
    let witness_binding = bindings
        .bindings
        .iter()
        .find(|row| row.projection == request.projection)
        .ok_or_else(|| eyre::eyre!("No required oracle binding for {}", request.projection))?;
    ensure!(
        witness_binding.environment == "release",
        "seed-missing requires a pinned previous-release witness; development-only input needs an explicit reviewed draft"
    );

    let outputs = request_outputs(request)?;
    let input = request.input.unwrap_or(request.file).to_owned();
    ProjectionName::validate(&input)?;
    ensure!(
        outputs.contains(&input),
        "Seed inputs must use one of their projected paths"
    );
    let core = checked_directory(&catalog.repo_root.join(CORE_ROOT))?;
    let metadata = CoreProjectInputs::for_catalog(&catalog)?;
    let inventory = discover_core_source_files(&core)?;
    for output in &outputs {
        ensure_absent(&core, output)?;
        ensure!(
            inventory.path_rule_owner(output).is_none(),
            "Another template owns {output}"
        );
    }
    let git = OracleGitRepository::open(&catalog.repo_root)?;
    let anchor_files = git.files_at_commit_filtered(
        &witness_binding.commit,
        &witness_binding.source_prefix,
        |path| path == request.file,
    )?;
    let anchor = anchor_files.get(request.file).ok_or_else(|| {
        eyre::eyre!(
            "Pinned release {} has no {}",
            request.projection,
            request.file
        )
    })?;
    ensure!(
        u64::try_from(anchor.bytes.len())? <= MAX_CORE_FILE_BYTES,
        "Seed witness exceeds the core file limit"
    );

    let mut witnesses = Vec::new();
    let mut membership = BTreeMap::new();
    for binding in &bindings.bindings {
        cancellation.bail_if_cancelled()?;
        let entry = catalog.catalog.entry(&binding.projection)?;
        ensure!(
            entry.target_id()? == binding.target_id
                && entry.environment.as_str() == binding.environment,
            "Oracle context no longer agrees with catalog: {}",
            binding.projection
        );
        let current = git.resolve_reference(&binding.reference)?;
        ensure!(
            current.commit == binding.commit && current.tree == binding.tree,
            "Oracle reference {} moved; inspect drift before authoring from a stale matrix",
            binding.reference
        );
        let revision = git.resolve_commit(&binding.commit)?;
        ensure!(
            revision.tree == binding.tree,
            "Pinned commit/tree mismatch for {}",
            binding.projection
        );
        let files =
            git.files_at_commit_filtered(&binding.commit, &binding.source_prefix, |path| {
                outputs.iter().any(|output| output == path)
            })?;
        let present = files.contains_key(request.file);
        for output in &outputs {
            ensure!(
                files.contains_key(output) == present,
                "Alias {output} has different membership in {}; use separate reviewed drafts",
                binding.projection
            );
            if let Some(file) = files.get(output) {
                ensure!(
                    file.mode == anchor.mode
                        && file.oid == anchor.oid
                        && file.bytes == anchor.bytes,
                    "Oracle variants differ for {output} in {}; use a conditional draft instead of automatic seeding",
                    binding.projection
                );
            }
        }
        if let Some(previous) = membership.insert(binding.target_id.clone(), present) {
            ensure!(
                previous == present,
                "Release/dev membership differs for {} on {}; feature ownership needs a reviewed draft",
                request.file,
                binding.target_id
            );
        }
        witnesses.push(OracleSeedWitness {
            projection: binding.projection.clone(),
            target_id: binding.target_id.clone(),
            reference: binding.reference.clone(),
            commit: binding.commit.clone(),
            present,
        });
    }
    let targets = SUPPORTED_TARGETS
        .iter()
        .filter(|(target, _)| membership.get(*target) == Some(&true))
        .map(|(target, _)| (*target).to_owned())
        .collect::<Vec<_>>();
    ensure!(
        !targets.is_empty(),
        "Seed has no witnessed target membership"
    );
    let bytes = seed_template(&anchor.bytes, &targets)?;
    let mut prospective = inventory.clone();
    for output in &outputs {
        prospective = prospective.with_template(output, &bytes)?;
    }
    for witness in &witnesses {
        cancellation.bail_if_cancelled()?;
        let context = catalog.context(&witness.projection)?;
        let before = select_core_inputs(&metadata, &context, &inventory)?;
        let after = select_core_inputs(&metadata, &context, &prospective)?;
        verify_selection(&before.inputs, &after.inputs, &outputs, witness.present)?;
        if witness.present {
            for output in &outputs {
                let artifact =
                    render_core_input(output, &after.inputs[output], bytes.clone(), &context)?;
                let compared = compare_project_bytes(
                    output,
                    &witness.target_id,
                    &anchor.bytes,
                    &artifact.output_bytes,
                    &bindings.comparison_policy,
                );
                ensure!(
                    compared.normalized_equal && compared.diagnostics.is_empty(),
                    "Seed template does not reproduce {output} in {}",
                    witness.projection
                );
            }
        }
    }
    let mut report = OracleSeedReport {
        schema: "sfm:projection_oracle_seed@2".into(),
        operation: "preview".into(),
        plan_identity: String::new(),
        writes_performed: false,
        projection: request.projection.into(),
        input: input.clone(),
        outputs,
        targets,
        oracle_commit: witness_binding.commit.clone(),
        oracle_blob: anchor.oid.clone(),
        oracle_mode: anchor.mode,
        source_identity: sha256(&anchor.bytes),
        source_bytes: anchor.bytes.len(),
        binding_identity: sha256(&binding_bytes),
        catalog_identity: catalog.catalog_sha256().to_owned(),
        feature_registry_identity: catalog.feature_definitions_sha256().to_owned(),
        source_inventory_identity: inventory.identity()?,
        authored_template_identity: sha256(&bytes),
        witnesses,
    };
    report.plan_identity = sha256(facet_json::to_string(&report)?.as_bytes());
    if request.apply {
        ensure!(
            request.reviewed_plan_identity == Some(report.plan_identity.as_str()),
            "Apply requires --reviewed-plan {} from this preview; changed inputs require a new preview",
            report.plan_identity
        );
        let current_catalog = CoreCatalog::load(&catalog.repo_root, invocation_dir)?;
        ensure!(
            current_catalog.catalog_bytes() == catalog.catalog_bytes()
                && current_catalog.feature_definitions_bytes()
                    == catalog.feature_definitions_bytes(),
            "Core catalog or feature registry changed during seed preflight; preview again"
        );
        ensure!(
            sha256(&read_bounded(
                &catalog.repo_root,
                ORACLES_PATH,
                1024 * 1024
            )?) == report.binding_identity,
            "Oracle bindings changed during seed preflight; preview again"
        );
        let current_core = checked_directory(&catalog.repo_root.join(CORE_ROOT))?;
        let current_inventory = discover_core_source_files(&current_core)?;
        ensure!(
            current_inventory.identity()? == report.source_inventory_identity,
            "Core source membership changed during seed preflight; preview again"
        );
        for binding in &bindings.bindings {
            cancellation.bail_if_cancelled()?;
            let current = git.resolve_reference(&binding.reference)?;
            ensure!(
                current.commit == binding.commit && current.tree == binding.tree,
                "Oracle reference {} moved during seed preflight; inspect drift before applying",
                binding.reference
            );
        }
        publish_templates(&core, &report.outputs, &bytes, anchor.mode, cancellation)?;
        report.operation = "apply".into();
        report.writes_performed = true;
    }
    Ok(report)
}

fn request_outputs(request: &OracleSeedRequest<'_>) -> Result<Vec<String>> {
    ensure!(
        request.output_aliases.len() < MAX_OUTPUTS,
        "Seed has too many output aliases"
    );
    let mut outputs = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for output in once(request.file).chain(request.output_aliases.iter().map(String::as_str)) {
        ProjectionName::validate(output)?;
        ensure!(
            in_scope(output),
            "Seed output {output} is excluded from the declared oracle scope"
        );
        ensure!(
            folded.insert(output.to_ascii_lowercase()),
            "Duplicate or case-aliased seed output {output}"
        );
        outputs.insert(output.to_owned());
    }
    Ok(outputs.into_iter().collect())
}

fn verify_selection(
    before: &BTreeMap<String, super::core_inputs::SelectedCoreInput>,
    after: &BTreeMap<String, super::core_inputs::SelectedCoreInput>,
    outputs: &[String],
    present: bool,
) -> Result<()> {
    for output in outputs {
        ensure!(
            !before.contains_key(output),
            "Seed output {output} is already selected; refine the existing authored input"
        );
        ensure!(
            after.contains_key(output) == present,
            "Prospective source membership for {output} does not match its oracle; core/src defaults must not leak into omitted targets"
        );
        if let Some(selected) = after.get(output) {
            ensure!(
                selected.input == *output,
                "Seed output {output} selects a different authored input"
            );
        }
    }
    let unchanged = after
        .iter()
        .filter(|(output, _)| !outputs.contains(output))
        .map(|(output, selected)| (output.clone(), selected.clone()))
        .collect::<BTreeMap<_, _>>();
    ensure!(
        &unchanged == before,
        "Seeding would change unrelated selected inputs"
    );
    Ok(())
}

/// Include the guard in the bytes published by the create-only transaction.
fn seed_template(source: &[u8], targets: &[String]) -> Result<Vec<u8>> {
    if targets.len() == SUPPORTED_TARGETS.len() {
        return Ok(source.to_vec());
    }
    let names = targets
        .iter()
        .map(|target| format!("targets.mc_{}", target.replace('.', "_")))
        .collect::<Vec<_>>();
    let guard = format!("{{% project_file_if {} %}}\n", names.join(" or "));
    let bytes = if from_utf8(source).is_ok() && !source.contains(&0) {
        let (bom, body) = source
            .strip_prefix(b"\xef\xbb\xbf")
            .map_or((&[][..], source), |s| (&b"\xef\xbb\xbf"[..], s));
        [bom, guard.as_bytes(), body].concat()
    } else {
        let encoded = STANDARD.encode(source);
        format!("{guard}{{% project_file_encoding base64 %}}\n{encoded}\n").into_bytes()
    };
    ensure!(
        u64::try_from(bytes.len())? <= MAX_CORE_FILE_BYTES,
        "Guarded seed exceeds the core file limit"
    );
    Ok(bytes)
}

fn ensure_absent(core: &Path, relative: &str) -> Result<PathBuf> {
    ProjectionName::validate(relative)?;
    let core = checked_directory(core)?;
    let mut parent = core;
    let components = relative.split('/').collect::<Vec<_>>();
    for (index, component) in components.iter().enumerate() {
        let candidate = parent.join(component);
        if parent.try_exists()? {
            for entry in fs::read_dir(&parent)? {
                let entry = entry?;
                let name = entry.file_name();
                if name
                    .to_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(component))
                {
                    ensure!(
                        name == OsStr::new(component),
                        "Core seed path has a case alias at {relative}"
                    );
                }
            }
        }
        match fs::symlink_metadata(&candidate) {
            Ok(_) if index + 1 == components.len() => {
                eyre::bail!("Core seed input already exists: {relative}; refusing overwrite")
            }
            Ok(_) => {
                checked_directory(&candidate)?;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(components[index..]
                    .iter()
                    .fold(parent, |path, part| path.join(part)));
            }
            Err(error) => return Err(error).wrap_err("Cannot inspect prospective core seed path"),
        }
        parent = candidate;
    }
    eyre::bail!("Core seed input already exists: {relative}")
}

fn create_parents(core: &Path, relative: &str) -> Result<()> {
    ProjectionName::validate(relative)?;
    let mut parent = checked_directory(core)?;
    let parts = relative.split('/').collect::<Vec<_>>();
    for part in &parts[..parts.len() - 1] {
        parent.push(part);
        match fs::create_dir(&parent) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).wrap_err("Cannot create core seed parent"),
        }
        checked_directory(&parent)?;
    }
    Ok(())
}

fn publish_templates(
    core: &Path,
    outputs: &[String],
    bytes: &[u8],
    mode: u32,
    cancellation: &CancellationToken,
) -> Result<()> {
    ensure!(
        matches!(mode, 0o100_644 | 0o100_755),
        "Unsupported seed mode"
    );
    let stage = core
        .parent()
        .ok_or_else(|| eyre::eyre!("core has no parent directory"))?;
    let mut pending = Vec::new();
    for output in outputs {
        cancellation.bail_if_cancelled()?;
        ensure_absent(core, output)?;
        create_parents(core, output)?;
        let mut file = tempfile::NamedTempFile::new_in(stage)?;
        file.write_all(bytes)?;
        #[cfg(unix)]
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
        file.as_file().sync_all()?;
        pending.push((output, file));
    }
    cancellation.bail_if_cancelled()?;
    for (output, file) in pending {
        let destination = ensure_absent(core, output)?;
        file.persist_noclobber(destination).map_err(|err| err.error)
            .wrap_err_with(|| format!("could not create {output}; completed seeds already contain their membership guards"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_publishes_guarded_bytes_without_overwriting_existing_inputs() {
        let temp = tempfile::tempdir().unwrap();
        let core = temp.path().join("core");
        fs::create_dir(&core).unwrap();
        let bytes = seed_template(b"first\r\nlast", &["1.19.2".into()]).unwrap();
        assert_eq!(
            bytes,
            b"{% project_file_if targets.mc_1_19_2 %}\nfirst\r\nlast"
        );
        let outputs = vec!["data/first.txt".into(), "data/second.txt".into()];
        publish_templates(
            &core,
            &outputs,
            &bytes,
            0o100_644,
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(fs::read(core.join(&outputs[1])).unwrap(), bytes);
        assert!(
            publish_templates(
                &core,
                &outputs,
                b"other",
                0o100_644,
                &CancellationToken::new()
            )
            .is_err()
        );
        assert_eq!(fs::read(core.join(&outputs[0])).unwrap(), bytes);
    }

    #[test]
    fn aliases_are_explicit_and_excluded_datagen_cache_cannot_be_seeded() {
        let aliases = vec!["gradle/code.xml".into()];
        let request = OracleSeedRequest {
            projection: "sfm-4.34.0/mc-1.19.2",
            file: "code.xml",
            input: None,
            output_aliases: &aliases,
            apply: false,
            reviewed_plan_identity: None,
        };
        assert_eq!(
            request_outputs(&request).unwrap(),
            ["code.xml", "gradle/code.xml"]
        );
        let request = OracleSeedRequest {
            file: "src/generated/resources/.cache/123",
            ..request
        };
        assert!(request_outputs(&request).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn seed_parent_symlink_and_existing_file_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let core = temp.path().join(CORE_ROOT);
        fs::create_dir_all(&core).unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, core.join("escape")).unwrap();
        assert!(ensure_absent(&core, "escape/input.xml").is_err());
        fs::write(core.join("existing.xml"), b"owned").unwrap();
        assert!(ensure_absent(&core, "existing.xml").is_err());
    }
}
