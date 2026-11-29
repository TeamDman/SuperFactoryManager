//! Invocation input store; retained bytes alone do not authorize execution.
//! Invocation-local immutable input snapshots and retained directory leases.
//! Reuses Windows ancestry leases and keeps read-shared files alive until drop.
//! Failure leaves the fresh directory for diagnosis; never overwrites or cleans.

use super::core_input_leases::DirectoryLeases;
use super::nfrt_file_open::open_new;
use super::nfrt_file_open::open_read;
use super::nfrt_file_open::regular;
use super::nfrt_producer_output_receipt::SealedNfrtProducerOutput;
use super::nfrt_project_owner::NfrtProjectOwner;
use super::provenance::sha256;
use crate::file_identity::file_identity;
#[cfg(windows)]
use crate::jar_build::VerifiedLocalDependencyPublication;
use crate::jar_build::nfrt_launch_contract;
use crate::jar_build::nfrt_launch_contract::PreparedNfrtInvocationInput;
use crate::jar_build::nfrt_preparation_phase::NfrtPreparationPhase;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use sha2::Digest;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
#[cfg(windows)]
use std::ffi::OsStr;
use std::fs;
use std::fs::File;
#[cfg(all(test, windows))]
use std::fs::OpenOptions;
use std::io;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;

const MAX_INPUTS: usize = 8192;
const MAX_BYTES: usize = 1024 * 1024 * 1024;

pub(crate) struct NfrtInputStore {
    root: PathBuf,
    contract_identity: String,
    project_preparation_identity: String,
    workspaces_declared: bool,
    generated: BTreeMap<String, String>,
    // Retain file and directory sharing exclusions for the entire invocation.
    files: Vec<File>,
    owned_payloads: Vec<(PathBuf, usize, String)>,
    leases: DirectoryLeases,
}

impl NfrtInputStore {
    pub(crate) fn create(
        project: &dyn NfrtProjectOwner,
        prepared: &PreparedNfrtInvocationInput,
    ) -> Result<Self> {
        Self::create_with_derived_root(project, prepared, None)
    }

    pub(crate) fn create_with_derived_root(
        project: &dyn NfrtProjectOwner,
        prepared: &PreparedNfrtInvocationInput,
        derived_cache_root: Option<&Path>,
    ) -> Result<Self> {
        let mut observation = NfrtPreparationPhase::start("input_store.create");
        project.recheck_source()?;
        let receipt = prepared.receipt();
        ensure!(
            receipt.preparation_identity == project.preparation_identity()?,
            "NFRT input store belongs to another checked project"
        );
        ensure!(
            facet_json::to_string(receipt)? == prepared.serialized(),
            "NFRT serialized contract differs from its private prepared receipt"
        );
        ensure!(
            !receipt.native_execution_enabled && !receipt.os_filesystem_attested,
            "Input transfer cannot claim native execution or prior filesystem attestation"
        );
        ensure!(
            receipt.fresh_work_root_required
                && !receipt.intermediate_cache_restore
                && !receipt.intermediate_cache_persistence
                && !receipt.launcher_probing,
            "NFRT input store requires the closed-input fresh-work contract"
        );
        let token = &receipt.invocation_id;
        validate_snapshots(prepared)?;

        let project_root = project.project().project_root();
        let (root, mut leases) = if let Some(root) = derived_cache_root {
            create_overridden_root(root, token)?
        } else {
            create_owned_root(project_root, token)?
        };
        let mut files = Vec::with_capacity(receipt.inputs.len() + 1);
        let mut owned_payloads = Vec::with_capacity(receipt.inputs.len());
        for (entry, bytes) in receipt.inputs.iter().zip(prepared.snapshots()) {
            let path = leases.prepare(&root, &entry.snapshot_relative_path)?;
            files.push(write_and_hold(&path, bytes, &entry.full_sha256)?);
            owned_payloads.push((path, bytes.len(), entry.full_sha256.clone()));
        }
        let contract_path = leases.prepare(&root, "contract.json")?;
        files.push(write_and_hold(
            &contract_path,
            prepared.serialized().as_bytes(),
            &prepared.contract_identity(),
        )?);
        project.recheck_source()?;
        let project_preparation_identity = project.preparation_identity()?;
        observation.work(
            receipt.inputs.len() as u64 + 1,
            receipt
                .inputs
                .iter()
                .map(|entry| entry.bytes as u64)
                .sum::<u64>()
                + prepared.serialized().len() as u64,
        );
        observation.success();
        Ok(Self {
            root,
            contract_identity: prepared.contract_identity(),
            project_preparation_identity,
            workspaces_declared: false,
            generated: BTreeMap::new(),
            files,
            owned_payloads,
            leases,
        })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn contract_identity(&self) -> &str {
        &self.contract_identity
    }

    /// Retire only paths created and recorded by this store. This requires a
    /// proof from independently read-back local publication, plus successful
    /// downstream consumption and child exit at the call site. Held directory
    /// ancestry remains live while exact file leaves are removed. Only sealed
    /// graph outputs with matching owned generated copies join that list;
    /// workspace directories, logs, receipts and unknown files remain intact.
    #[cfg(windows)]
    #[expect(
        clippy::too_many_lines,
        reason = "Keep the publication proof, complete preflight and exact unlink in one visible lifecycle boundary."
    )]
    pub(crate) fn retire_published_payloads(
        &mut self,
        publication: &VerifiedLocalDependencyPublication,
        receipts: &[&super::nfrt_producer_output_receipt::NfrtProducerOutputReceipt; 2],
        sealed_graph_outputs: &[super::nfrt_producer_output_receipt::NfrtProducerOutputReceipt],
    ) -> Result<(usize, u64)> {
        ensure!(
            publication.confirms(&self.contract_identity, receipts),
            "NeoForm retirement lacks the matching verified publication"
        );
        for receipt in receipts {
            ensure!(
                receipt
                    .snapshot_relative_path
                    .starts_with("inputs/generated/")
                    && self.owned_payloads.iter().any(|(path, bytes, hash)| {
                        *path == self.root.join(&receipt.snapshot_relative_path)
                            && *bytes == receipt.bytes
                            && *hash == receipt.full_sha256
                    }),
                "NeoForm compiler output lacks an exact owned payload"
            );
            ensure!(
                self.generated.get(&receipt.snapshot_relative_path) == Some(&receipt.full_sha256),
                "NeoForm compiler output is not owned by this input store"
            );
        }
        let mut retirement_payloads = self.owned_payloads.clone();
        let mut unique_paths = retirement_payloads
            .iter()
            .map(|(path, _, _)| path.clone())
            .collect::<BTreeSet<_>>();
        ensure!(
            sealed_graph_outputs.len() <= 256,
            "Oversized NeoForm graph output set"
        );
        for receipt in sealed_graph_outputs {
            let relative = &receipt.declaration.output_relative_path;
            let components = relative.split('/').collect::<Vec<_>>();
            ensure!(
                components.len() == 3
                    && components[0] == "work"
                    && !components[1].is_empty()
                    && !components[2].is_empty()
                    && components[1]
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
                    && components[2]
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric()
                            || matches!(byte, b'_' | b'-' | b'.'))
                    && receipt.scope.prepared_contract_sha256 == self.contract_identity
                    && receipt.scope.project_preparation_sha256
                        == self.project_preparation_identity
                    && self.generated.get(&receipt.snapshot_relative_path)
                        == Some(&receipt.full_sha256),
                "NeoForm graph output lacks an owned sealed copy"
            );
            let path = self.root.join(relative);
            ensure!(
                unique_paths.insert(path.clone()),
                "Duplicate NeoForm retirement path"
            );
            retirement_payloads.push((path, receipt.bytes, receipt.full_sha256.clone()));
        }
        // The pinned recompile action writes its class tree solely to archive
        // work/recompile/output.jar. Admit those leaves only when every class
        // is present byte-for-byte in that sealed graph output. Unknown files,
        // links or an incomplete archive keep the whole tree for diagnosis.
        if let Some(recompile) = sealed_graph_outputs
            .iter()
            .find(|receipt| receipt.declaration.output_relative_path == "work/recompile/output.jar")
        {
            for (path, bytes, hash) in
                verified_recompile_classes(&self.root, &mut self.leases, recompile)?
            {
                ensure!(
                    unique_paths.insert(path.clone()),
                    "Duplicate recompile scratch path"
                );
                retirement_payloads.push((path, bytes, hash));
            }
        }
        let mut total = 0_u64;
        for (path, bytes, expected) in &retirement_payloads {
            #[cfg(windows)]
            let parent = path
                .parent()
                .ok_or_else(|| eyre::eyre!("owned payload has no parent"))?;
            self.leases.prepare(parent, "reserved-leaf")?;
            let mut file = open_read(path)?;
            let metadata = file.metadata()?;
            ensure!(
                regular(&metadata) && metadata.len() == u64::try_from(*bytes)?,
                "owned NeoForm payload changed type or length"
            );
            let identity = file_identity(&file)?;
            let mut hash = Sha256::new();
            let mut buffer = vec![0_u8; 64 * 1024];
            loop {
                let count = file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                hash.update(&buffer[..count]);
            }
            ensure!(
                format!("sha256:{:x}", hash.finalize()) == *expected
                    && file.metadata()?.len() == metadata.len()
                    && file_identity(&file)? == identity,
                "owned NeoForm payload changed before retirement"
            );
            total = total
                .checked_add(metadata.len())
                .ok_or_else(|| eyre::eyre!("NeoForm retirement size overflow"))?;
            ensure!(
                total <= 4 * 1024 * 1024 * 1024,
                "NeoForm owned payload budget exceeded"
            );
        }
        self.files.clear();
        let mut removed = 0_usize;
        let mut bytes = 0_u64;
        for (path, _, _) in &retirement_payloads {
            let metadata = fs::symlink_metadata(path).wrap_err_with(|| {
                format!(
                    "NeoForm retirement stopped after {removed} files and {bytes} bytes at {}",
                    path.display()
                )
            })?;
            ensure!(
                metadata.is_file() && !super::checked_path::is_reparse(&metadata),
                "owned NeoForm payload changed type before unlink"
            );
            fs::remove_file(path).wrap_err_with(|| {
                format!(
                    "NeoForm retirement stopped after {removed} files and {bytes} bytes at {}",
                    path.display()
                )
            })?;
            removed += 1;
            bytes += metadata.len();
        }
        Ok((removed, bytes))
    }

    /// Materialize the CLI's embedded adapter in this fresh invocation, never
    /// adopt compiled classes or Java source from an external fixture/cache.
    pub(crate) fn publish_host_sources(
        &mut self,
        sources: &[(&str, &[u8])],
    ) -> Result<(Vec<PathBuf>, PathBuf)> {
        let mut observation = NfrtPreparationPhase::start("input_store.publish_host_sources");
        ensure!(
            !self.workspaces_declared,
            "Host compilation follows graph execution"
        );
        ensure!(
            sources.len() == 15,
            "Incomplete embedded host source bundle"
        );
        let mut names = BTreeSet::new();
        let mut total = 0_usize;
        for (name, bytes) in sources {
            let stem = name
                .strip_suffix(".java")
                .ok_or_else(|| eyre::eyre!("Host source is not Java"))?;
            ensure!(
                !stem.is_empty()
                    && stem.len() <= 128
                    && stem.bytes().all(|b| b.is_ascii_alphanumeric())
                    && names.insert(name.to_ascii_lowercase())
                    && !bytes.is_empty(),
                "Unsafe, empty or duplicated host source"
            );
            total = total
                .checked_add(bytes.len())
                .ok_or_else(|| eyre::eyre!("Host source byte overflow"))?;
            ensure!(total <= 2 * 1024 * 1024, "Oversized host source bundle");
        }
        for relative in ["adapter", "adapter/src", "adapter/classes"] {
            let path = self.leases.prepare(&self.root, relative)?;
            fs::create_dir(&path)?;
            self.leases.prepare(&path, "reserved-leaf")?;
        }
        let mut paths = Vec::with_capacity(sources.len());
        for (name, bytes) in sources {
            let path = self
                .leases
                .prepare(&self.root, &format!("adapter/src/{name}"))?;
            let hash = sha256(bytes);
            self.files.push(write_and_hold(&path, bytes, &hash)?);
            self.owned_payloads
                .push((path.clone(), bytes.len(), hash.clone()));
            paths.push(path);
        }
        observation.work(sources.len() as u64, total as u64);
        observation.success();
        Ok((paths, self.root.join("adapter/classes")))
    }

    /// Seal the completed javac output into one immutable classpath JAR.
    /// Java must not load from the writable compiler output directory.
    pub(crate) fn publish_host_jar(&mut self, sources: &[(&str, &[u8])]) -> Result<PathBuf> {
        let mut observation = NfrtPreparationPhase::start("input_store.publish_host_jar");
        let mut directory = self.root.join("adapter/classes");
        for component in ["ca", "teamdman", "sfm", "toolchain", "nfrt"] {
            self.leases.prepare(&directory, "reserved-leaf")?;
            let children = fs::read_dir(&directory)?.collect::<io::Result<Vec<_>>>()?;
            ensure!(
                children.len() == 1 && children[0].file_name() == component,
                "Host compiler emitted an unexpected package tree"
            );
            directory.push(component);
        }
        self.leases.prepare(&directory, "reserved-leaf")?;
        let expected = sources
            .iter()
            .map(|(name, _)| {
                name.strip_suffix(".java")
                    .ok_or_else(|| eyre::eyre!("Invalid embedded source name"))
            })
            .collect::<Result<BTreeSet<_>>>()?;
        let mut classes = fs::read_dir(&directory)?.collect::<io::Result<Vec<_>>>()?;
        ensure!(
            (15..=256).contains(&classes.len()),
            "Invalid compiled host class count"
        );
        let class_count = classes.len();
        classes.sort_by_key(fs::DirEntry::file_name);
        let mut top_level = BTreeSet::new();
        let mut archive = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        let mut total = 0_usize;
        for class in classes {
            let name = class
                .file_name()
                .into_string()
                .map_err(|name| eyre::eyre!("Host class name is not UTF-8: {name:?}"))?;
            let stem = name
                .strip_suffix(".class")
                .ok_or_else(|| eyre::eyre!("Host compiler emitted a non-class file"))?;
            ensure!(
                stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'$')
                    && expected.contains(stem.split('$').next().unwrap_or_default()),
                "Host compiler emitted a foreign class"
            );
            if !stem.contains('$') {
                top_level.insert(stem.to_owned());
            }
            let mut file = open_read(&class.path())?;
            let metadata = file.metadata()?;
            ensure!(
                metadata.is_file()
                    && metadata.len() > 0
                    && metadata.len() <= 1024 * 1024
                    && regular(&metadata),
                "Compiled host class is not a bounded regular file"
            );
            let identity = file_identity(&file)?;
            let mut bytes = Vec::new();
            (&mut file).take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() as u64 == metadata.len()
                    && bytes.starts_with(&[0xca, 0xfe, 0xba, 0xbe])
                    && file_identity(&file)? == identity
                    && file.metadata()?.len() == metadata.len(),
                "Compiled host class changed during sealing"
            );
            total = total
                .checked_add(bytes.len())
                .ok_or_else(|| eyre::eyre!("Host class byte overflow"))?;
            ensure!(
                total <= 16 * 1024 * 1024,
                "Compiled host bundle is oversized"
            );
            archive.start_file(
                format!("ca/teamdman/sfm/toolchain/nfrt/{name}"),
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )?;
            archive.write_all(&bytes)?;
            self.owned_payloads
                .push((class.path(), bytes.len(), sha256(&bytes)));
            self.files.push(file);
        }
        ensure!(
            top_level
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                == expected,
            "Host compiler omitted an embedded top-level class"
        );
        let bytes = archive.finish()?.into_inner();
        let path = self
            .leases
            .prepare(&self.root, "adapter/host-adapter.jar")?;
        self.files
            .push(write_and_hold(&path, &bytes, &sha256(&bytes))?);
        self.owned_payloads
            .push((path.clone(), bytes.len(), sha256(&bytes)));
        observation.work(class_count as u64, total as u64);
        observation.success();
        Ok(path)
    }

    /// Snapshot the source-owned access transformer, never a physical-file guess.
    /// This descriptor is bound to both the original contract and current source
    /// ownership. Empty/absent inputs remain explicit; no inferred AT is added.
    pub(crate) fn publish_project_inputs(&mut self, project: &dyn NfrtProjectOwner) -> Result<()> {
        const AT: &str = "src/main/resources/META-INF/accesstransformer.cfg";
        #[derive(facet::Facet)]
        struct ProjectInput {
            source_output: String,
            snapshot_relative_path: String,
            bytes: usize,
            sha256: String,
        }
        #[derive(facet::Facet)]
        struct Descriptor {
            schema: String,
            contract_identity: String,
            project_preparation_identity: String,
            inputs: Vec<ProjectInput>,
        }
        let mut observation = NfrtPreparationPhase::start("input_store.publish_project_inputs");
        project.recheck_source()?;
        ensure!(
            project.preparation_identity()? == self.project_preparation_identity,
            "Project input belongs to another invocation source owner"
        );
        let mut inputs = Vec::new();
        if project.project().receipt().files.contains_key(AT) {
            let selected = project.project().selected_input(AT)?;
            let bytes = selected.output_bytes();
            ensure!(
                bytes.len() <= 128 * 1024,
                "Oversized project access transformer"
            );
            let relative = "inputs/project/accesstransformer.cfg";
            let parent = self.root.join("inputs/project");
            fs::create_dir(&parent)?;
            let path = self.leases.prepare(&self.root, relative)?;
            let hash = sha256(bytes);
            self.files.push(write_and_hold(&path, bytes, &hash)?);
            self.owned_payloads
                .push((path.clone(), bytes.len(), hash.clone()));
            inputs.push(ProjectInput {
                source_output: AT.to_owned(),
                snapshot_relative_path: relative.to_owned(),
                bytes: bytes.len(),
                sha256: hash,
            });
        }
        let descriptor = Descriptor {
            schema: "sfm:nfrt_project_inputs@1".to_owned(),
            contract_identity: self.contract_identity.clone(),
            project_preparation_identity: project.preparation_identity()?,
            inputs,
        };
        let text = facet_json::to_string(&descriptor)?;
        let path = self.leases.prepare(&self.root, "project-inputs.json")?;
        self.files.push(write_and_hold(
            &path,
            text.as_bytes(),
            &sha256(text.as_bytes()),
        )?);
        project.recheck_source()?;
        observation.work(
            1 + descriptor.inputs.len() as u64,
            descriptor
                .inputs
                .iter()
                .map(|entry| entry.bytes as u64)
                .sum::<u64>()
                + text.len() as u64,
        );
        observation.success();
        Ok(())
    }

    /// Publish only immutable copies sealed for this invocation's contract.
    /// Existing paths are never adopted. Repeated consumers reuse our retained
    /// file handle only after the entire batch has passed identity checks.
    pub(crate) fn publish_generated(
        &mut self,
        outputs: &[SealedNfrtProducerOutput],
    ) -> Result<Vec<PathBuf>> {
        let mut observation = NfrtPreparationPhase::start("input_store.publish_generated");
        ensure!(
            self.workspaces_declared,
            "Generated outputs require the owned graph workspaces"
        );
        ensure!(outputs.len() <= 256, "Oversized generated consumer batch");
        let mut batch = BTreeMap::new();
        let mut total = 0_usize;
        for output in outputs {
            output.recheck()?;
            let receipt = output.receipt();
            ensure!(
                receipt.scope.prepared_contract_sha256 == self.contract_identity,
                "Generated output belongs to another prepared invocation"
            );
            let name = receipt
                .snapshot_relative_path
                .strip_prefix("inputs/generated/")
                .ok_or_else(|| eyre::eyre!("Generated output is outside the snapshot root"))?;
            let slot = name
                .strip_suffix(".bin")
                .ok_or_else(|| eyre::eyre!("Generated output has another suffix"))?;
            ensure!(
                slot.len() == 4 && slot.bytes().all(|byte| byte.is_ascii_digit()),
                "Generated output has a noncanonical slot"
            );
            if let Some(previous) = self.generated.get(&receipt.snapshot_relative_path) {
                ensure!(
                    previous == &receipt.full_sha256,
                    "Previously published generated slot changed"
                );
            }
            if let Some(previous) = batch.insert(
                receipt.snapshot_relative_path.clone(),
                receipt.full_sha256.clone(),
            ) {
                ensure!(
                    previous == receipt.full_sha256,
                    "Conflicting generated consumers"
                );
            } else {
                total = total
                    .checked_add(receipt.bytes)
                    .ok_or_else(|| eyre::eyre!("Generated byte overflow"))?;
                ensure!(total <= MAX_BYTES, "Generated batch is oversized");
            }
        }
        let mut paths = Vec::with_capacity(outputs.len());
        let mut written_files = 0_u64;
        let mut written_bytes = 0_u64;
        for output in outputs {
            let receipt = output.receipt();
            let path = self
                .leases
                .prepare(&self.root, &receipt.snapshot_relative_path)?;
            if !self.generated.contains_key(&receipt.snapshot_relative_path) {
                let file = write_and_hold(&path, output.bytes(), &receipt.full_sha256)?;
                self.files.push(file);
                self.owned_payloads.push((
                    path.clone(),
                    output.bytes().len(),
                    receipt.full_sha256.clone(),
                ));
                written_files += 1;
                written_bytes += receipt.bytes as u64;
                self.generated.insert(
                    receipt.snapshot_relative_path.clone(),
                    receipt.full_sha256.clone(),
                );
            }
            paths.push(path);
        }
        tracing::info!(target: "sfm::nfrt_preparation", phase = "input_store.publish_generated", requested_outputs = outputs.len(), written_files, reused_outputs = outputs.len() as u64 - written_files, written_bytes, "NFRT generated-input publication counts");
        observation.work(written_files, written_bytes);
        observation.success();
        Ok(paths)
    }

    /// Preflight the complete fresh graph before any directory creation.
    /// A failed creation poisons this declaration; retained directories are
    /// diagnostic evidence, never reusable invocation workspaces.
    pub(crate) fn create_workspaces(&mut self, node_ids: &[String]) -> Result<()> {
        let mut observation = NfrtPreparationPhase::start("input_store.create_workspaces");
        ensure!(
            !self.workspaces_declared,
            "Workspace graph already declared"
        );
        ensure!(
            !node_ids.is_empty() && node_ids.len() <= 256,
            "Invalid workspace graph size"
        );
        let mut names = BTreeSet::new();
        let mut paths = Vec::with_capacity(node_ids.len());
        for id in node_ids {
            ensure!(
                !id.is_empty()
                    && id.len() <= 128
                    && id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'),
                "Unsafe workspace node ID"
            );
            let folded = id.to_ascii_lowercase();
            ensure!(
                !["con", "prn", "aux", "nul"].contains(&folded.as_str())
                    && !(folded.len() == 4
                        && (folded.starts_with("com") || folded.starts_with("lpt"))
                        && matches!(folded.as_bytes()[3], b'1'..=b'9')),
                "Reserved Windows workspace node ID"
            );
            ensure!(
                names.insert(folded),
                "Duplicate or case-aliased workspace node ID"
            );
            let path = self.leases.prepare(&self.root, &format!("work/{id}"))?;
            match fs::symlink_metadata(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => return Err(error.into()),
                Ok(_) => {
                    eyre::bail!("Workspace path already exists");
                }
            }
            paths.push(path);
        }
        self.workspaces_declared = true;
        for path in paths {
            fs::create_dir(&path)?;
            self.leases.prepare(&path, "reserved-leaf")?;
        }
        observation.work(node_ids.len() as u64, 0);
        observation.success();
        Ok(())
    }
}

/// Verify each class against the sealed recompile archive before the common
/// retirement preflight. Only exact file leaves are removed; directories and
/// all failed/incomplete invocation work are retained.
#[cfg(windows)]
const MAX_RECOMPILE_CLASSES: usize = 16_384;

#[cfg(windows)]
const MAX_CLASS_BYTES: u64 = 512 * 1024 * 1024;

#[cfg(windows)]
fn read_recompile_archive_entries(
    archive: &mut zip::ZipArchive<File>,
) -> Result<BTreeMap<String, (u64, String)>> {
    let mut archived = BTreeMap::new();
    let mut total = 0_u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if Path::new(entry.name()).extension() != Some(OsStr::new("class")) || entry.is_dir() {
            continue;
        }
        super::checked_path::validate_relative_path(entry.name())?;
        ensure!(
            archived.len() < MAX_RECOMPILE_CLASSES,
            "Too many recompile classes"
        );
        total = total
            .checked_add(entry.size())
            .ok_or_else(|| eyre::eyre!("Recompile archive size overflow"))?;
        ensure!(total <= MAX_CLASS_BYTES, "Recompile class budget exceeded");
        let mut digest = Sha256::new();
        let mut buffer = vec![0_u8; 64 * 1024].into_boxed_slice();
        let mut read_bytes = 0_u64;
        loop {
            let count = entry.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            read_bytes += u64::try_from(count)?;
            ensure!(read_bytes <= entry.size(), "Recompile archive entry grew");
            digest.update(&buffer[..count]);
        }
        ensure!(
            read_bytes == entry.size(),
            "Recompile archive entry was truncated"
        );
        ensure!(
            archived
                .insert(
                    entry.name().to_owned(),
                    (read_bytes, format!("sha256:{:x}", digest.finalize()))
                )
                .is_none(),
            "Duplicate recompile class in archive"
        );
    }
    Ok(archived)
}

#[cfg(windows)]
fn verified_recompile_classes(
    root: &Path,
    leases: &mut DirectoryLeases,
    receipt: &super::nfrt_producer_output_receipt::NfrtProducerOutputReceipt,
) -> Result<Vec<(PathBuf, usize, String)>> {
    let classes = root.join("work/recompile/classes");
    leases.prepare(&classes, "reserved-leaf")?;
    let archive_path = root.join(&receipt.declaration.output_relative_path);
    let archive_file = open_read(&archive_path)?;
    ensure!(
        regular(&archive_file.metadata()?)
            && archive_file.metadata()?.len() == u64::try_from(receipt.bytes)?,
        "Recompile archive changed before scratch retirement"
    );
    let mut archive = zip::ZipArchive::new(archive_file)?;
    let mut archived = read_recompile_archive_entries(&mut archive)?;
    let mut pending = vec![classes.clone()];
    let mut members = Vec::new();
    let mut seen_bytes = 0_u64;
    while let Some(directory) = pending.pop() {
        leases.prepare(&directory, "reserved-leaf")?;
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)?;
            ensure!(
                !super::checked_path::is_reparse(&metadata),
                "Recompile class tree contains a reparse point"
            );
            if metadata.is_dir() {
                pending.push(path);
                continue;
            }
            ensure!(
                regular(&metadata),
                "Recompile class tree contains a non-file"
            );
            let name = path
                .strip_prefix(&classes)?
                .components()
                .map(|part| {
                    part.as_os_str()
                        .to_str()
                        .ok_or_else(|| eyre::eyre!("Non-UTF8 class path"))
                })
                .collect::<Result<Vec<_>>>()?
                .join("/");
            super::checked_path::validate_relative_path(&name)?;
            ensure!(
                Path::new(&name).extension() == Some(OsStr::new("class")),
                "Unexpected recompile class-tree file"
            );
            let (bytes, expected) = archived
                .remove(&name)
                .ok_or_else(|| eyre::eyre!("Class is absent from sealed recompile archive"))?;
            ensure!(
                metadata.len() == bytes,
                "Recompile class length differs from archive"
            );
            seen_bytes = seen_bytes
                .checked_add(bytes)
                .ok_or_else(|| eyre::eyre!("Recompile class size overflow"))?;
            ensure!(
                members.len() < MAX_RECOMPILE_CLASSES && seen_bytes <= MAX_CLASS_BYTES,
                "Recompile class-tree budget exceeded"
            );
            let mut file = open_read(&path)?;
            let mut digest = Sha256::new();
            let mut buffer = vec![0_u8; 64 * 1024].into_boxed_slice();
            loop {
                let count = file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            ensure!(
                format!("sha256:{:x}", digest.finalize()) == expected,
                "Recompile class differs from sealed archive"
            );
            members.push((path, usize::try_from(bytes)?, expected));
        }
    }
    ensure!(
        !members.is_empty() && archived.is_empty(),
        "Recompile class tree and sealed archive differ"
    );
    Ok(members)
}

fn validate_snapshots(prepared: &PreparedNfrtInvocationInput) -> Result<()> {
    let mut observation = NfrtPreparationPhase::start("input_store.validate_snapshots");
    let entries = &prepared.receipt().inputs;
    let snapshots = prepared.snapshots();
    ensure!(
        !entries.is_empty() && entries.len() <= MAX_INPUTS && entries.len() == snapshots.len(),
        "Invalid NFRT snapshot cardinality"
    );
    let mut total = 0_usize;
    for (index, (entry, bytes)) in entries.iter().zip(snapshots).enumerate() {
        ensure!(
            entry.snapshot_relative_path
                == nfrt_launch_contract::original_snapshot_path(index, entry.coordinate.as_deref()),
            "NFRT input has a non-generated or reordered snapshot path"
        );
        ensure!(
            !bytes.is_empty() && bytes.len() == entry.bytes && sha256(bytes) == entry.full_sha256,
            "NFRT input snapshot identity changed"
        );
        total = total
            .checked_add(bytes.len())
            .ok_or_else(|| eyre::eyre!("NFRT byte count overflow"))?;
        ensure!(total <= MAX_BYTES, "NFRT snapshot batch is oversized");
    }
    observation.work(entries.len() as u64, total as u64);
    observation.success();
    Ok(())
}

fn create_overridden_root(derived_root: &Path, token: &str) -> Result<(PathBuf, DirectoryLeases)> {
    ensure!(
        !token.is_empty()
            && token.len() <= 128
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
        "Unsafe NFRT invocation token"
    );
    let checked = super::checked_path::checked_directory(derived_root)?;
    ensure!(
        dunce::simplified(&checked).as_os_str() == derived_root.as_os_str(),
        "Derived NFRT root has an aliased spelling"
    );
    let mut leases = DirectoryLeases::default();
    leases.prepare(derived_root, "reserved-leaf")?;
    let parent = derived_root.join("nfrt");
    match fs::create_dir(&parent) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error.into()),
    }
    leases.prepare(&parent, "reserved-leaf")?;
    create_fresh_invocation(&parent, token, leases)
}

fn create_owned_root(project_root: &Path, token: &str) -> Result<(PathBuf, DirectoryLeases)> {
    ensure!(
        !token.is_empty()
            && token.len() <= 128
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Unsafe NFRT invocation token"
    );
    let mut leases = DirectoryLeases::default();
    let mut parent = project_root.to_owned();
    // Acquire each parent before creating or accepting its next child.
    // No create_dir_all traversal can silently follow a reparse point.
    leases.prepare(&parent, "reserved-leaf")?;
    // Keep invocation paths short for Windows Java tools that cannot open MAX_PATH-length JARs.
    // The full validated token, fresh create_dir refusal, and ancestry leases are unchanged.
    for component in ["build", "sfm-toolchain", "nfrt"] {
        let next = parent.join(component);
        match fs::create_dir(&next) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error.into()),
        }
        leases.prepare(&next, "reserved-leaf")?;
        parent = next;
    }
    create_fresh_invocation(&parent, token, leases)
}

fn create_fresh_invocation(
    parent: &Path,
    token: &str,
    mut leases: DirectoryLeases,
) -> Result<(PathBuf, DirectoryLeases)> {
    let root = parent.join(format!("n-{token}"));
    // Existing invocations, even apparently complete ones, are refused.
    fs::create_dir(&root)?;
    leases.prepare(&root, "reserved-leaf")?;
    // Rust is the sole creator. Java binds this root without creating it.
    for relative in [
        "home",
        "work",
        "inputs",
        "inputs/artifacts",
        "inputs/generated",
    ] {
        let directory = root.join(relative);
        fs::create_dir(&directory)?;
        leases.prepare(&directory, "reserved-leaf")?;
    }
    Ok((root, leases))
}

fn write_and_hold(path: &Path, bytes: &[u8], expected: &str) -> Result<File> {
    let mut observation = NfrtPreparationPhase::start("input_store.write_and_hold");
    let mut output = open_new(path)?;
    output.write_all(bytes)?;
    NfrtPreparationPhase::run("input_store.sync_all", || Ok(output.sync_all()?))?;
    drop(output);
    // Reopen after writing, verify through this held handle, then retain it.
    // A concurrent replacement in the gap must match the full expected bytes.
    let mut input = open_read(path)?;
    let metadata = input.metadata()?;
    ensure!(
        metadata.is_file() && regular(&metadata) && metadata.len() == u64::try_from(bytes.len())?,
        "NFRT snapshot is not the expected regular file"
    );
    let mut verification = NfrtPreparationPhase::start("input_store.held_sha256_verification");
    let mut hash = Sha256::new();
    let mut total = 0_usize;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(count)
            .ok_or_else(|| eyre::eyre!("NFRT snapshot read overflow"))?;
        ensure!(total <= bytes.len(), "NFRT snapshot grew while reading");
        hash.update(&buffer[..count]);
    }
    ensure!(
        total == bytes.len() && format!("sha256:{:x}", hash.finalize()) == expected,
        "NFRT snapshot held-handle hash mismatch"
    );
    verification.work(1, total as u64);
    verification.success();
    observation.work(1, bytes.len() as u64);
    observation.success();
    Ok(input)
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::nfrt_producer_output_receipt::NfrtProducerDeclaration;
    use super::super::nfrt_producer_output_receipt::NfrtProducerOutputReceipt;
    use super::super::nfrt_producer_output_receipt::NfrtProducerScope;
    use super::*;

    fn retirement_receipt(
        contract: &str,
        relative: &str,
        bytes: &[u8],
    ) -> super::super::nfrt_producer_output_receipt::NfrtProducerOutputReceipt {
        NfrtProducerOutputReceipt {
            schema: "fixture".to_owned(),
            scope: NfrtProducerScope {
                invocation_id: "fixture".to_owned(),
                prepared_contract_sha256: contract.to_owned(),
                project_preparation_sha256: "fixture".to_owned(),
                source_lock_sha256: "fixture".to_owned(),
                recipe_id: "fixture".to_owned(),
                graph_plan_sha256: "fixture".to_owned(),
                tool_sdk_sha256: "fixture".to_owned(),
            },
            declaration: NfrtProducerDeclaration {
                producer_id: "fixture".to_owned(),
                output_id: "output".to_owned(),
                output_type: "JAR".to_owned(),
                output_relative_path: relative.to_owned(),
                producer_inputs_sha256: "fixture".to_owned(),
                tool_classpath_and_arguments_sha256: "fixture".to_owned(),
            },
            snapshot_relative_path: relative.to_owned(),
            bytes: bytes.len(),
            full_sha256: sha256(bytes),
            completion_was_fresh: true,
            inherited_cache_restore_disabled: true,
            memory_snapshot_immutable: true,
            os_filesystem_attested: true,
            native_execution_enabled: false,
        }
    }

    #[test]
    fn verified_publication_retires_only_exact_store_owned_payloads() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let (root, leases) = create_owned_root(fixture.path(), "retire-proof")?;
        let contract = format!("sha256:{}", "a".repeat(64));
        let receipts = [
            retirement_receipt(&contract, "inputs/generated/0001.bin", b"classes"),
            retirement_receipt(&contract, "inputs/generated/0002.bin", b"sources"),
        ];
        let mut store = NfrtInputStore {
            root: root.clone(),
            contract_identity: contract.clone(),
            project_preparation_identity: "fixture".to_owned(),
            workspaces_declared: false,
            generated: BTreeMap::new(),
            files: Vec::new(),
            owned_payloads: Vec::new(),
            leases,
        };
        for receipt in &receipts {
            let path = store
                .leases
                .prepare(&root, &receipt.snapshot_relative_path)?;
            let bytes = if receipt.snapshot_relative_path.ends_with("0001.bin") {
                b"classes".as_slice()
            } else {
                b"sources".as_slice()
            };
            store
                .files
                .push(write_and_hold(&path, bytes, &receipt.full_sha256)?);
            store
                .owned_payloads
                .push((path, bytes.len(), receipt.full_sha256.clone()));
            store.generated.insert(
                receipt.snapshot_relative_path.clone(),
                receipt.full_sha256.clone(),
            );
        }
        store.create_workspaces(&["fixture".to_owned()])?;
        fs::write(root.join("contract.json"), b"retained contract")?;
        fs::write(root.join("work/untracked.log"), b"retained diagnostic")?;
        let mut graph_output = receipts[0].clone();
        graph_output.declaration.output_relative_path = "work/fixture/output.jar".to_owned();
        let graph_path = store
            .leases
            .prepare(&root, &graph_output.declaration.output_relative_path)?;
        drop(write_and_hold(
            &graph_path,
            b"classes",
            &graph_output.full_sha256,
        )?);
        let refs = [&receipts[0], &receipts[1]];
        let wrong = VerifiedLocalDependencyPublication::fixture(
            "wrong",
            [
                receipts[0].full_sha256.clone(),
                receipts[1].full_sha256.clone(),
            ],
        );
        assert!(
            store
                .retire_published_payloads(&wrong, &refs, &[graph_output.clone()])
                .is_err()
        );
        assert!(root.join("inputs/generated/0001.bin").exists());
        assert!(fs::rename(&root, fixture.path().join("replacement")).is_err());
        let proof = VerifiedLocalDependencyPublication::fixture(
            &contract,
            [
                receipts[0].full_sha256.clone(),
                receipts[1].full_sha256.clone(),
            ],
        );
        let mut changed_graph = graph_output.clone();
        changed_graph.full_sha256 = "sha256:changed".to_owned();
        assert!(
            store
                .retire_published_payloads(&proof, &refs, &[changed_graph])
                .is_err()
        );
        assert!(graph_path.exists());
        assert_eq!(
            store.retire_published_payloads(&proof, &refs, &[graph_output])?,
            (3, 21)
        );
        assert!(!root.join("inputs/generated/0001.bin").exists());
        assert!(!root.join("inputs/generated/0002.bin").exists());
        assert!(!graph_path.exists());
        assert_eq!(fs::read(root.join("contract.json"))?, b"retained contract");
        assert_eq!(
            fs::read(root.join("work/untracked.log"))?,
            b"retained diagnostic"
        );
        Ok(())
    }

    #[test]
    fn recompile_class_tree_requires_sealed_archive_and_preserves_unknown_files() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let (root, leases) = create_owned_root(fixture.path(), "recompile-proof")?;
        let contract = format!("sha256:{}", "b".repeat(64));
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        archive.start_file(
            "pkg/Example.class",
            zip::write::SimpleFileOptions::default(),
        )?;
        archive.write_all(b"class")?;
        archive.start_file("resource.txt", zip::write::SimpleFileOptions::default())?;
        archive.write_all(b"resource")?;
        let archive_bytes = archive.finish()?.into_inner();
        let receipts = [
            retirement_receipt(&contract, "inputs/generated/0001.bin", b"classes"),
            retirement_receipt(&contract, "inputs/generated/0002.bin", b"sources"),
        ];
        let mut graph = retirement_receipt(&contract, "inputs/generated/0003.bin", &archive_bytes);
        graph.declaration.output_relative_path = "work/recompile/output.jar".to_owned();
        let mut store = NfrtInputStore {
            root: root.clone(),
            contract_identity: contract.clone(),
            project_preparation_identity: "fixture".to_owned(),
            workspaces_declared: false,
            generated: BTreeMap::new(),
            files: Vec::new(),
            owned_payloads: Vec::new(),
            leases,
        };
        for (receipt, bytes) in [
            (&receipts[0], b"classes".as_slice()),
            (&receipts[1], b"sources".as_slice()),
            (&graph, archive_bytes.as_slice()),
        ] {
            let path = store
                .leases
                .prepare(&root, &receipt.snapshot_relative_path)?;
            store
                .files
                .push(write_and_hold(&path, bytes, &receipt.full_sha256)?);
            store
                .owned_payloads
                .push((path, bytes.len(), receipt.full_sha256.clone()));
            store.generated.insert(
                receipt.snapshot_relative_path.clone(),
                receipt.full_sha256.clone(),
            );
        }
        store.create_workspaces(&["recompile".to_owned()])?;
        let class_dir = root.join("work/recompile/classes/pkg");
        fs::create_dir_all(&class_dir)?;
        let class = class_dir.join("Example.class");
        fs::write(&class, b"class")?;
        let output = root.join(&graph.declaration.output_relative_path);
        fs::write(&output, &archive_bytes)?;
        let proof = VerifiedLocalDependencyPublication::fixture(
            &contract,
            [
                receipts[0].full_sha256.clone(),
                receipts[1].full_sha256.clone(),
            ],
        );
        let refs = [&receipts[0], &receipts[1]];
        let diagnostic = class_dir.join("diagnostic.txt");
        fs::write(&diagnostic, b"unknown")?;
        assert!(
            store
                .retire_published_payloads(&proof, &refs, &[graph.clone()])
                .is_err()
        );
        assert!(class.exists() && output.exists() && diagnostic.exists());
        fs::remove_file(&diagnostic)?;
        fs::write(&class, b"wrong")?;
        assert!(
            store
                .retire_published_payloads(&proof, &refs, &[graph.clone()])
                .is_err()
        );
        assert!(class.exists() && output.exists());
        fs::write(&class, b"class")?;
        let (count, bytes) = store.retire_published_payloads(&proof, &refs, &[graph])?;
        assert_eq!(count, 5);
        assert_eq!(bytes, 14 + 2 * archive_bytes.len() as u64 + 5);
        assert!(!class.exists() && !output.exists());
        assert!(class_dir.is_dir());
        Ok(())
    }

    #[test]
    fn recompile_class_count_guard_refuses_oversized_archive_without_retirement() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let (root, mut leases) = create_owned_root(fixture.path(), "recompile-count")?;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for index in 0..=MAX_RECOMPILE_CLASSES {
            writer.start_file(
                format!("pkg/C{index:05}.class"),
                zip::write::SimpleFileOptions::default(),
            )?;
            writer.write_all(b"class")?;
        }
        let bytes = writer.finish()?.into_inner();
        let mut receipt = retirement_receipt(
            &format!("sha256:{}", "b".repeat(64)),
            "inputs/generated/0003.bin",
            &bytes,
        );
        receipt.declaration.output_relative_path = "work/recompile/output.jar".to_owned();
        fs::create_dir_all(root.join("work/recompile/classes"))?;
        let original = root.join(&receipt.declaration.output_relative_path);
        fs::write(&original, bytes)?;
        let failure = verified_recompile_classes(&root, &mut leases, &receipt).unwrap_err();
        assert!(failure.to_string().contains("Too many recompile classes"));
        assert!(
            original.is_file(),
            "refusal must preserve the original archive"
        );
        Ok(())
    }

    #[test]
    fn recompile_class_count_guard_accepts_observed_1211_size_with_exact_tree() -> Result<()> {
        // The retained 1.21.1 producer has 8,276 classes, just above the old
        // 8,192 limit. Exercise the new range without relaxing byte/path checks.
        const OBSERVED_CLASSES: usize = 8_276;
        let fixture = tempfile::tempdir()?;
        let (root, mut leases) = create_owned_root(fixture.path(), "recompile-observed-count")?;
        let class_dir = root.join("work/recompile/classes/pkg");
        fs::create_dir_all(&class_dir)?;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for index in 0..OBSERVED_CLASSES {
            let name = format!("C{index:05}.class");
            writer.start_file(
                format!("pkg/{name}"),
                zip::write::SimpleFileOptions::default(),
            )?;
            writer.write_all(b"class")?;
            fs::write(class_dir.join(name), b"class")?;
        }
        let bytes = writer.finish()?.into_inner();
        let mut receipt = retirement_receipt(
            &format!("sha256:{}", "b".repeat(64)),
            "inputs/generated/0003.bin",
            &bytes,
        );
        receipt.declaration.output_relative_path = "work/recompile/output.jar".to_owned();
        let original = root.join(&receipt.declaration.output_relative_path);
        fs::write(&original, bytes)?;
        let leaves = verified_recompile_classes(&root, &mut leases, &receipt)?;
        assert_eq!(leaves.len(), OBSERVED_CLASSES);
        assert!(
            original.is_file(),
            "verification must not retire the archive"
        );
        Ok(())
    }

    #[test]
    fn embedded_host_jar_guards_membership_and_holds_its_classpath_bytes() -> Result<()> {
        // Header-only class fixtures exercise filesystem/ZIP guards, not JVM
        // validity. Actual Java compilation/loading has its separate real run.
        for variant in ["complete", "missing", "foreign"] {
            let fixture = tempfile::tempdir()?;
            let (root, leases) = create_owned_root(fixture.path(), "host-bundle")?;
            let mut store = NfrtInputStore {
                root,
                contract_identity: format!("sha256:{}", "0".repeat(64)),
                project_preparation_identity: format!("sha256:{}", "1".repeat(64)),
                workspaces_declared: false,
                generated: BTreeMap::new(),
                files: Vec::new(),
                owned_payloads: Vec::new(),
                leases,
            };
            let names = (0..15)
                .map(|index| format!("SFMFixture{index}.java"))
                .collect::<Vec<_>>();
            let sources = names
                .iter()
                .map(|name| (name.as_str(), b"fixture only".as_slice()))
                .collect::<Vec<_>>();
            let (_, mut directory) = store.publish_host_sources(&sources)?;
            for component in ["ca", "teamdman", "sfm", "toolchain", "nfrt"] {
                directory.push(component);
                fs::create_dir(&directory)?;
            }
            for index in 0..if variant == "missing" { 14 } else { 15 } {
                fs::write(
                    directory.join(format!("SFMFixture{index}.class")),
                    [0xca, 0xfe, 0xba, 0xbe, 0],
                )?;
            }
            if variant == "foreign" {
                fs::write(directory.join("Foreign.class"), [0xca, 0xfe, 0xba, 0xbe, 0])?;
            }
            let result = store.publish_host_jar(&sources);
            if variant == "complete" {
                let path = result?;
                let archive = zip::ZipArchive::new(File::open(&path)?)?;
                assert_eq!(archive.len(), 15);
                assert!(OpenOptions::new().write(true).open(&path).is_err());
                assert!(
                    store.publish_host_jar(&sources).is_err(),
                    "Existing sealed JAR must not be overwritten"
                );
                drop(archive);
            } else {
                assert!(
                    result.is_err(),
                    "Incomplete/foreign classes were admitted: {variant}"
                );
                assert!(!store.root().join("adapter/host-adapter.jar").exists());
            }
            drop(store);
        }
        Ok(())
    }

    #[test]
    fn fresh_root_is_complete_leased_and_never_adopts_previous_invocations() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let (root, mut leases) = create_owned_root(fixture.path(), "proof-1")?;
        assert_eq!(
            root,
            fixture.path().join("build/sfm-toolchain/nfrt/n-proof-1")
        );
        for relative in ["home", "work", "inputs/artifacts", "inputs/generated"] {
            ensure!(
                root.join(relative).is_dir(),
                "Invocation layout is incomplete"
            );
        }
        let path = leases.prepare(&root, "inputs/generated/frame.jar")?;
        let bytes = b"sealed producer";
        let held = write_and_hold(&path, bytes, &sha256(bytes))?;
        ensure!(
            fs::read(&path)? == bytes,
            "Held ancestry blocked child reading"
        );
        ensure!(
            fs::rename(&root, root.with_file_name("moved-root")).is_err(),
            "Root was replaceable"
        );
        ensure!(
            create_owned_root(fixture.path(), "proof-1").is_err(),
            "Live root was adopted"
        );
        drop(held);
        drop(leases);
        ensure!(
            create_owned_root(fixture.path(), "proof-1").is_err(),
            "Retained root was adopted"
        );
        ensure!(fs::read(&path)? == bytes, "Refusal changed retained input");
        fs::rename(&root, root.with_file_name("moved-root"))?;
        Ok(())
    }

    #[test]
    fn invalid_invocation_tokens_fail_before_creating_build_tree() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        for token in [
            "",
            "../escape",
            "a/b",
            "a\\b",
            ".",
            "with space",
            "with:colon",
        ] {
            ensure!(
                create_owned_root(fixture.path(), token).is_err(),
                "Unsafe token was accepted"
            );
            ensure!(
                !fixture.path().join("build").exists(),
                "Invalid token had write effects"
            );
        }
        ensure!(
            create_owned_root(fixture.path(), &"x".repeat(129)).is_err(),
            "Oversized token was accepted"
        );
        ensure!(
            !fixture.path().join("build").exists(),
            "Oversized token had write effects"
        );
        Ok(())
    }

    #[test]
    fn non_directory_build_parent_is_refused_without_changing_it() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("build");
        fs::write(&path, b"not a directory")?;
        ensure!(
            create_owned_root(fixture.path(), "proof").is_err(),
            "File parent was accepted"
        );
        ensure!(
            fs::read(&path)? == b"not a directory",
            "Refusal changed file parent"
        );
        Ok(())
    }

    #[test]
    fn snapshot_allows_child_reads_but_blocks_write_rename_and_delete_until_drop() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("snapshot.bin");
        let bytes = b"verified input";
        let held = write_and_hold(&path, bytes, &sha256(bytes))?;
        ensure!(fs::read(&path)? == bytes, "Child read was blocked");
        ensure!(
            OpenOptions::new().write(true).open(&path).is_err(),
            "Concurrent write was allowed"
        );
        ensure!(
            fs::rename(&path, fixture.path().join("moved.bin")).is_err(),
            "Rename was allowed"
        );
        ensure!(fs::remove_file(&path).is_err(), "Delete was allowed");
        drop(held);
        ensure!(
            OpenOptions::new().write(true).open(&path).is_ok(),
            "Sharing exclusion outlived its owner"
        );
        Ok(())
    }

    #[test]
    fn repeat_does_not_adopt_or_overwrite_an_existing_snapshot() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("snapshot.bin");
        let bytes = b"original";
        let held = write_and_hold(&path, bytes, &sha256(bytes))?;
        ensure!(
            write_and_hold(&path, b"replacement", &sha256(b"replacement")).is_err(),
            "Existing snapshot was adopted"
        );
        ensure!(fs::read(&path)? == bytes, "Existing snapshot changed");
        drop(held);
        ensure!(
            write_and_hold(&path, bytes, &sha256(bytes)).is_err(),
            "Identical existing bytes bypassed create-only semantics"
        );
        Ok(())
    }

    #[test]
    fn mismatched_digest_refuses_a_store_handle_and_preserves_diagnostic_bytes() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let path = fixture.path().join("snapshot.bin");
        ensure!(
            write_and_hold(&path, b"actual", &sha256(b"different")).is_err(),
            "Wrong digest produced a held snapshot"
        );
        ensure!(
            fs::read(&path)? == b"actual",
            "Failure cleaned or changed diagnostic input"
        );
        Ok(())
    }

    #[test]
    fn overridden_root_uses_derived_namespace_without_creating_project_build() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let project = fixture.path().join("source-project");
        let derived = fixture.path().join("derived");
        fs::create_dir(&project)?;
        fs::create_dir(&derived)?;
        // NativeCacheRoot supplies normal canonical spelling, not a verbatim alias.
        let project = dunce::canonicalize(&project)?;
        let derived = dunce::canonicalize(&derived)?;
        let (overridden, overridden_leases) = create_overridden_root(&derived, "override-proof")?;
        assert_eq!(overridden, derived.join("nfrt/n-override-proof"));
        for relative in [
            "home",
            "work",
            "inputs",
            "inputs/artifacts",
            "inputs/generated",
        ] {
            ensure!(
                overridden.join(relative).is_dir(),
                "Override layout is incomplete"
            );
        }
        ensure!(
            !project.join("build").exists(),
            "Override unexpectedly created the default project build tree"
        );
        let (default, default_leases) = create_owned_root(&project, "default-proof")?;
        assert_eq!(
            default,
            project.join("build/sfm-toolchain/nfrt/n-default-proof")
        );
        assert_ne!(overridden, default);
        ensure!(
            overridden.is_dir(),
            "Default creation disturbed the override"
        );
        drop(default_leases);
        drop(overridden_leases);
        Ok(())
    }

    #[test]
    fn overridden_root_rejects_unsafe_tokens_before_creating_nfrt() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let derived = dunce::canonicalize(fixture.path())?;
        for token in [
            "",
            "../escape",
            "a/b",
            "a\\b",
            ".",
            "with space",
            "with:colon",
        ] {
            let error = match create_overridden_root(&derived, token) {
                Ok(_) => {
                    eyre::bail!("Unsafe override token was accepted: {token:?}");
                }
                Err(error) => error,
            };
            ensure!(
                error.to_string().contains("Unsafe NFRT invocation token"),
                "Token validation was bypassed"
            );
            ensure!(
                !derived.join("nfrt").exists(),
                "Invalid token created the NFRT namespace"
            );
        }
        ensure!(
            create_overridden_root(&derived, &"x".repeat(129)).is_err(),
            "Oversized override token was accepted"
        );
        ensure!(
            !derived.join("nfrt").exists(),
            "Oversized token created the NFRT namespace"
        );
        ensure!(
            fs::read_dir(&derived)?.next().is_none(),
            "Invalid token left filesystem effects"
        );
        Ok(())
    }

    #[test]
    fn overridden_root_refuses_live_and_retained_invocations_without_changing_evidence()
    -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let derived = dunce::canonicalize(fixture.path())?;
        let (root, leases) = create_overridden_root(&derived, "retained-proof")?;
        let sentinel = root.join("work/sentinel.bin");
        let evidence = b"retained invocation evidence";
        fs::write(&sentinel, evidence)?;
        ensure!(
            create_overridden_root(&derived, "retained-proof").is_err(),
            "Live override invocation was adopted"
        );
        assert_eq!(fs::read(&sentinel)?, evidence);
        drop(leases);
        ensure!(
            create_overridden_root(&derived, "retained-proof").is_err(),
            "Retained override invocation was adopted"
        );
        assert_eq!(fs::read(&sentinel)?, evidence);
        for relative in ["home", "work", "inputs/artifacts", "inputs/generated"] {
            ensure!(
                root.join(relative).is_dir(),
                "Refusal changed retained invocation layout"
            );
        }
        Ok(())
    }

    #[test]
    fn overridden_root_rejects_non_directory_nfrt_ancestry_without_changing_evidence() -> Result<()>
    {
        let fixture = tempfile::tempdir()?;
        let derived = dunce::canonicalize(fixture.path())?;
        let blocked = derived.join("nfrt");
        let evidence = b"existing non-directory namespace";
        fs::write(&blocked, evidence)?;
        ensure!(
            create_overridden_root(&derived, "blocked-proof").is_err(),
            "A non-directory NFRT ancestor was accepted"
        );
        ensure!(
            fs::symlink_metadata(&blocked)?.is_file(),
            "Refusal replaced the existing namespace"
        );
        assert_eq!(fs::read(&blocked)?, evidence);
        assert_eq!(fs::read_dir(&derived)?.count(), 1);
        Ok(())
    }
}
