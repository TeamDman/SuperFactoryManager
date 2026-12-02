use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::dependency_inventory::AcquisitionStatus;
use crate::dependency_inventory::DependencyInventory;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::apply_java4shell_mitigation_to_command;
use crate::jar_build::hash::ContentHash;
use crate::jar_build::hash::ContentHashAlgorithm;
use crate::jdk::ResolvedJava;
use crate::jdk::resolve_java_for_lockfile;
use crate::payload_fetcher::PayloadFetcher;
use crate::payload_fetcher::write_payload_atomically;
use crate::source_cache::SourceCacheLayout;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::read_jdk_pins;
use crate::toolchain_lockfile_schema::version::v3::ArtifactV3;
use crate::toolchain_lockfile_schema::version::v3::DecompileSourceDeclarationV3;
use crate::toolchain_lockfile_schema::version::v3::DecompileSourceDerivedChecksV3;
use crate::toolchain_lockfile_schema::version::v3::DecompileSourceProviderV3;
use eyre::Context;
use facet::Facet;
use sha2::Digest;
use sha2::Sha256;
use std::fs;
use std::io::Read;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::str::from_utf8;
use std::thread;
use std::time::Duration;

pub(crate) const FINGERPRINT_FILE: &str = ".sfm-decompile-fingerprint";
const INVENTORY_FILE: &str = ".sfm-decompile-inventory.json";
const INVENTORY_SCHEMA: &str = "sfm.decompile-output-inventory/1";
const SEALED_FINGERPRINT_PREFIX: &str = "sfm-decompile-tree-v2\n";
const VINEFLOWER_ARGUMENTS: &[&str] = &["--folder"];
const VINEFLOWER_LIBRARY_POLICY: &str = "no-external-libraries";
const VINEFLOWER_MAPPING_POLICY: &str = "no-external-mappings";
const REQUIRED_JAVA_MAJOR: u32 = 17;

/// # Errors
/// Returns an error if the binary, decompiler, or requested source recipe is unavailable.
pub fn configure_decompile_sources(
    host: &MinecraftToolchainEnvironment,
    inventory: &DependencyInventory,
    component: &toolchain_lockfile_schema::version::v3::DependencyComponentV3,
    decompiler_component: &toolchain_lockfile_schema::version::v3::DependencyComponentV3,
    roots: Vec<String>,
) -> eyre::Result<DecompileSourceProviderV3> {
    let binary = inventory.artifact(component)?;
    derive_locked_decompile_provider(
        host,
        inventory,
        binary,
        decompiler_component,
        "vineflower",
        roots,
    )
}

/// Derive a content-addressed decompile provider from artifacts already
/// authenticated by the effective lock. This does not mutate the lockfile or
/// inspect ambient Maven/Gradle caches.
pub(crate) fn derive_locked_decompile_provider(
    host: &MinecraftToolchainEnvironment,
    inventory: &DependencyInventory,
    binary: &ArtifactV3,
    decompiler_component: &toolchain_lockfile_schema::version::v3::DependencyComponentV3,
    provider_id: &str,
    roots: Vec<String>,
) -> eyre::Result<DecompileSourceProviderV3> {
    let runtime = VineflowerRunner(host).prepare(inventory)?;
    derive_locked_decompile_provider_with_runtime(
        inventory,
        binary,
        decompiler_component,
        provider_id,
        roots,
        &runtime.runtime_identity,
    )
}

pub(crate) fn derive_locked_decompile_provider_with_runtime(
    inventory: &DependencyInventory,
    binary: &ArtifactV3,
    decompiler_component: &toolchain_lockfile_schema::version::v3::DependencyComponentV3,
    provider_id: &str,
    roots: Vec<String>,
    runtime_identity: &str,
) -> eyre::Result<DecompileSourceProviderV3> {
    let decompiler = inventory.artifact(decompiler_component)?;
    let fingerprint = decompile_fingerprint(binary.hash, decompiler.hash, runtime_identity);
    Ok(DecompileSourceProviderV3 {
        id: provider_id.to_owned(),
        declaration: DecompileSourceDeclarationV3 { roots },
        derived_checks: DecompileSourceDerivedChecksV3 {
            binary_artifact_id: binary.id.clone(),
            decompiler_artifact_id: decompiler.id.clone(),
            tree_cache_path: SourceCacheLayout::decompiled(binary.hash, &fingerprint),
            fingerprint,
        },
    })
}

pub(crate) fn acquire_locked_decompiled_sources(
    host: &MinecraftToolchainEnvironment,
    inventory: &DependencyInventory,
    provider: &DecompileSourceProviderV3,
    cancellation_token: &CancellationToken,
    fetcher: &dyn PayloadFetcher,
) -> eyre::Result<()> {
    acquire_with_runner(
        inventory,
        provider,
        cancellation_token,
        fetcher,
        &VineflowerRunner(host),
    )
}

fn acquire_with_runner(
    inventory: &DependencyInventory,
    provider: &DecompileSourceProviderV3,
    cancellation_token: &CancellationToken,
    fetcher: &dyn PayloadFetcher,
    runner: &dyn DecompileRunner,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    let binary = inventory
        .artifact_by_id(&provider.derived_checks.binary_artifact_id)
        .ok_or_else(|| {
            eyre::eyre!(
                "Unknown decompile binary artifact '{}'.",
                provider.derived_checks.binary_artifact_id
            )
        })?;
    let decompiler = inventory
        .artifact_by_id(&provider.derived_checks.decompiler_artifact_id)
        .ok_or_else(|| {
            eyre::eyre!(
                "Unknown decompiler artifact '{}'.",
                provider.derived_checks.decompiler_artifact_id
            )
        })?;
    let tree = inventory.local_path(&provider.derived_checks.tree_cache_path)?;
    let _lock = acquire_source_lock(&tree)?;
    let prepared = runner.prepare(inventory)?;
    let fingerprint =
        decompile_fingerprint(binary.hash, decompiler.hash, &prepared.runtime_identity);
    if fingerprint != provider.derived_checks.fingerprint {
        eyre::bail!(
            "Locked decompile fingerprint mismatch for '{}': expected {}, got {}. Use the Java runtime and options recorded when this provider was configured.",
            provider.id,
            provider.derived_checks.fingerprint,
            fingerprint
        );
    }
    if completed_tree_matches(&tree, &fingerprint, &provider.declaration.roots) {
        return Ok(());
    }

    let binary_path = acquire_locked_artifact(inventory, binary, cancellation_token, fetcher)?;
    let decompiler_path =
        acquire_locked_artifact(inventory, decompiler, cancellation_token, fetcher)?;
    cancellation_token.bail_if_cancelled()?;
    materialize_tree(
        runner,
        &prepared,
        MaterializeRequest {
            decompiler: &decompiler_path,
            binary: &binary_path,
            output: &tree,
            fingerprint: &fingerprint,
            roots: &provider.declaration.roots,
            cancellation_token,
        },
    )
}

pub(crate) fn acquire_locked_artifact(
    inventory: &DependencyInventory,
    artifact: &ArtifactV3,
    cancellation_token: &CancellationToken,
    fetcher: &dyn PayloadFetcher,
) -> eyre::Result<PathBuf> {
    let path = inventory.local_path(&artifact.cache_path)?;
    if inventory.locked_file_status(&artifact.cache_path, artifact.hash)?
        == AcquisitionStatus::Acquired
    {
        return Ok(path);
    }
    let url = artifact.url.as_deref().ok_or_else(|| {
        eyre::eyre!(
            "Locked artifact '{}' has no downloadable URL and is not present in the cache.",
            artifact.id
        )
    })?;
    let bytes = fetcher.fetch(url, cancellation_token)?.ok_or_else(|| {
        eyre::eyre!(
            "Locked artifact '{}' is no longer available: {url}",
            artifact.id
        )
    })?;
    cancellation_token.bail_if_cancelled()?;
    let actual = ContentHash::from_bytes(&bytes, artifact.hash.algorithm);
    if actual != artifact.hash {
        eyre::bail!(
            "Locked artifact hash mismatch for {}: expected {}, got {}",
            artifact.id,
            artifact.hash,
            actual
        );
    }
    write_payload_atomically(&path, &bytes)?;
    Ok(path)
}

#[derive(Clone, Copy)]
struct MaterializeRequest<'a> {
    decompiler: &'a Path,
    binary: &'a Path,
    output: &'a Path,
    fingerprint: &'a str,
    roots: &'a [String],
    cancellation_token: &'a CancellationToken,
}

fn materialize_tree(
    runner: &dyn DecompileRunner,
    prepared: &PreparedDecompiler,
    request: MaterializeRequest<'_>,
) -> eyre::Result<()> {
    let parent = request.output.parent().ok_or_else(|| {
        eyre::eyre!(
            "Decompiled source tree has no parent: {}",
            request.output.display()
        )
    })?;
    fs::create_dir_all(parent)
        .wrap_err_with(|| format!("Failed to create source cache parent {}", parent.display()))?;
    let temporary = tempfile::Builder::new()
        .prefix(".sfm-decompile-")
        .tempdir_in(parent)
        .wrap_err_with(|| format!("Failed to create staging directory in {}", parent.display()))?;
    let staged_tree = temporary.path().join("tree");
    fs::create_dir(&staged_tree)
        .wrap_err_with(|| format!("Failed to create {}", staged_tree.display()))?;
    runner.run(
        prepared,
        request.decompiler,
        request.binary,
        &staged_tree,
        request.cancellation_token,
    )?;
    request.cancellation_token.bail_if_cancelled()?;
    validate_roots(&staged_tree, request.roots)?;
    let inventory = snapshot_decompiled_tree(&staged_tree)?;
    fs::write(
        staged_tree.join(INVENTORY_FILE),
        facet_json::to_string(&inventory)?,
    )?;
    fs::write(
        staged_tree.join(FINGERPRINT_FILE),
        format!("{SEALED_FINGERPRINT_PREFIX}{}", request.fingerprint),
    )
    .wrap_err_with(|| {
        format!(
            "Failed to write decompile fingerprint in {}",
            staged_tree.display()
        )
    })?;
    if request.output.exists() {
        eyre::bail!(
            "Existing decompiled source tree is incomplete or mismatched; refusing to replace a possible live reader: {}",
            request.output.display()
        );
    }
    fs::rename(&staged_tree, request.output).wrap_err_with(|| {
        format!(
            "Failed to publish decompiled source tree {} to {}",
            staged_tree.display(),
            request.output.display()
        )
    })?;
    Ok(())
}

pub(crate) fn completed_tree_matches(tree: &Path, fingerprint: &str, roots: &[String]) -> bool {
    if !tree.is_dir() {
        return false;
    }
    let Ok(recorded) = fs::read_to_string(tree.join(FINGERPRINT_FILE)) else {
        return false;
    };
    if validate_roots(tree, roots).is_err() {
        return false;
    }
    if recorded == fingerprint {
        // Existing locked v1 trees predate the output inventory. Preserve their
        // readability, but do not mistake this legacy check for byte integrity.
        return true;
    }
    if recorded != format!("{SEALED_FINGERPRINT_PREFIX}{fingerprint}") {
        return false;
    }
    let Ok(bytes) = fs::read(tree.join(INVENTORY_FILE)) else {
        return false;
    };
    let Ok(encoded) = from_utf8(&bytes) else {
        return false;
    };
    let Ok(expected) = facet_json::from_str::<DecompileOutputInventory>(encoded) else {
        return false;
    };
    if expected.schema != INVENTORY_SCHEMA {
        return false;
    }
    snapshot_decompiled_tree(tree).is_ok_and(|actual| actual == expected)
}

#[derive(Facet, PartialEq, Eq)]
struct DecompileOutputInventory {
    schema: String,
    entries: Vec<DecompileOutputEntry>,
}

#[derive(Facet, PartialEq, Eq)]
struct DecompileOutputEntry {
    path: String,
    directory: bool,
    bytes: u64,
    sha256: Option<String>,
}

fn snapshot_decompiled_tree(tree: &Path) -> eyre::Result<DecompileOutputInventory> {
    let mut pending = vec![tree.to_path_buf()];
    let mut entries = Vec::new();
    while let Some(directory) = pending.pop() {
        for item in fs::read_dir(&directory)? {
            let item = item?;
            let path = item.path();
            let relative = path.strip_prefix(tree)?;
            if relative == Path::new(FINGERPRINT_FILE) || relative == Path::new(INVENTORY_FILE) {
                continue;
            }
            let name = relative
                .to_str()
                .ok_or_else(|| eyre::eyre!("Non-UTF-8 decompiled source path"))?
                .replace('\\', "/");
            let metadata = fs::symlink_metadata(&path)?;
            let kind = metadata.file_type();
            if kind.is_dir() {
                pending.push(path);
                entries.push(DecompileOutputEntry {
                    path: name,
                    directory: true,
                    bytes: 0,
                    sha256: None,
                });
            } else if kind.is_file() {
                let mut file = fs::File::open(&path)?;
                let mut hash = Sha256::new();
                let mut buffer = [0_u8; 16 * 1024];
                loop {
                    let count = file.read(&mut buffer)?;
                    if count == 0 {
                        break;
                    }
                    hash.update(&buffer[..count]);
                }
                entries.push(DecompileOutputEntry {
                    path: name,
                    directory: false,
                    bytes: metadata.len(),
                    sha256: Some(format!("{:x}", hash.finalize())),
                });
            } else {
                eyre::bail!("Unsupported decompiled source entry: {}", path.display());
            }
            if entries.len() > 250_000 {
                eyre::bail!("Decompiled source tree has too many entries");
            }
        }
    }
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(DecompileOutputInventory {
        schema: INVENTORY_SCHEMA.to_owned(),
        entries,
    })
}

fn validate_roots(tree: &Path, roots: &[String]) -> eyre::Result<()> {
    for root in roots {
        let path = Path::new(root);
        if path.is_absolute()
            || path
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            eyre::bail!("Decompiled source root must be a relative normalized path: {root}");
        }
        let resolved = tree.join(path);
        if !resolved.is_dir() {
            eyre::bail!(
                "Configured decompiled source root does not exist in generated output: {}",
                resolved.display()
            );
        }
    }
    Ok(())
}

fn acquire_source_lock(tree: &Path) -> eyre::Result<ArtifactLock> {
    let file_name = tree.file_name().ok_or_else(|| {
        eyre::eyre!(
            "Decompiled source tree has no file name: {}",
            tree.display()
        )
    })?;
    ArtifactLock::acquire(
        tree.with_file_name(format!("{}.lock", file_name.to_string_lossy())),
        tree.display().to_string(),
    )
}

fn decompile_fingerprint(
    binary_hash: ContentHash,
    decompiler_hash: ContentHash,
    runtime_identity: &str,
) -> String {
    ContentHash::from_bytes(
        format!(
            "format=sfm-decompile-v1\nbinary={binary_hash}\nmappings={VINEFLOWER_MAPPING_POLICY}\ndecompiler={decompiler_hash}\nruntime={runtime_identity}\narguments={}\nlibraries={VINEFLOWER_LIBRARY_POLICY}\n",
            VINEFLOWER_ARGUMENTS.join("\u{1f}"),
        )
        .as_bytes(),
        ContentHashAlgorithm::Blake3,
    )
    .to_string()
}

struct PreparedDecompiler {
    executable: PathBuf,
    runtime_identity: String,
}

fn decompile_runtime_identity(java: &ResolvedJava) -> String {
    match java.pin_sha512.as_deref() {
        Some(digest) => format!("{}\nlockfile-jbrsdk-sha512={digest}", java.version_output),
        None => java.version_output.clone(),
    }
}

trait DecompileRunner {
    fn prepare(&self, inventory: &DependencyInventory) -> eyre::Result<PreparedDecompiler>;

    fn run(
        &self,
        prepared: &PreparedDecompiler,
        decompiler: &Path,
        binary: &Path,
        output: &Path,
        cancellation_token: &CancellationToken,
    ) -> eyre::Result<()>;
}

struct VineflowerRunner<'a>(&'a MinecraftToolchainEnvironment);

fn select_decompiler_java_major(
    pins: Option<&[toolchain_lockfile_schema::version::v4::JdkPinV4]>,
) -> u32 {
    pins.and_then(|pins| {
        pins.iter()
            .map(|pin| pin.major)
            .filter(|&major| major >= REQUIRED_JAVA_MAJOR)
            .min()
    })
    .unwrap_or(REQUIRED_JAVA_MAJOR)
}

impl DecompileRunner for VineflowerRunner<'_> {
    fn prepare(&self, inventory: &DependencyInventory) -> eyre::Result<PreparedDecompiler> {
        let pins = read_jdk_pins(&inventory.original_input).wrap_err_with(|| {
            format!(
                "Failed to read JDK pins from {}",
                inventory.lockfile_path.display()
            )
        })?;
        let required_major = select_decompiler_java_major(pins.as_deref());
        let cache_root = inventory
            .cache_home
            .0
            .join("minecraft-toolchain")
            .join("jbrsdk");
        let java = resolve_java_for_lockfile(
            self.0,
            None,
            pins.as_deref(),
            required_major,
            &cache_root,
            false,
        )?;
        let runtime_identity = decompile_runtime_identity(&java);
        Ok(PreparedDecompiler {
            executable: java.executable,
            runtime_identity,
        })
    }

    fn run(
        &self,
        prepared: &PreparedDecompiler,
        decompiler: &Path,
        binary: &Path,
        output: &Path,
        cancellation_token: &CancellationToken,
    ) -> eyre::Result<()> {
        cancellation_token.bail_if_cancelled()?;
        let mut command = Command::new(&prepared.executable);
        self.0.configure_java_process(&mut command);
        apply_java4shell_mitigation_to_command(&mut command, &[], Some(self.0));
        let mut child = command
            .arg("-jar")
            .arg(decompiler)
            .args(VINEFLOWER_ARGUMENTS)
            .arg(binary)
            .arg(output)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .wrap_err_with(|| {
                format!(
                    "Failed to launch Vineflower using {}",
                    prepared.executable.display()
                )
            })?;
        let status = loop {
            if let Some(status) = child.try_wait().wrap_err("Failed to poll Vineflower")? {
                break status;
            }
            if cancellation_token.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                cancellation_token.bail_if_cancelled()?;
            }
            thread::sleep(Duration::from_millis(250));
        };
        let output_result = child
            .wait_with_output()
            .wrap_err("Failed to collect Vineflower output")?;
        if !status.success() {
            eyre::bail!(
                "Vineflower exited with {} while decompiling {}: {}",
                output_result.status,
                binary.display(),
                String::from_utf8_lossy(&output_result.stderr).trim()
            );
        }
        cancellation_token.bail_if_cancelled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branch_targets::BranchName;
    use crate::branch_targets::WorktreePath;
    use crate::branch_targets::WorktreeTarget;
    use crate::paths::CacheHome;
    use crate::toolchain_lockfile_schema::read_current;
    use crate::toolchain_lockfile_schema::version::v3::ArtifactProvenanceV3;
    use crate::toolchain_lockfile_schema::version::v4::ArtifactLockfileV4;
    use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
    use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
    use std::cell::Cell;

    struct NeverFetcher;

    impl PayloadFetcher for NeverFetcher {
        fn fetch(
            &self,
            _url: &str,
            _cancellation_token: &CancellationToken,
        ) -> eyre::Result<Option<Vec<u8>>> {
            panic!("validated decompiled sources must not fetch artifacts")
        }
    }

    struct FixtureRunner {
        runs: Cell<u32>,
    }

    impl DecompileRunner for FixtureRunner {
        fn prepare(&self, _inventory: &DependencyInventory) -> eyre::Result<PreparedDecompiler> {
            Ok(PreparedDecompiler {
                executable: PathBuf::from("fixture-java"),
                runtime_identity: "fixture Java 17".to_owned(),
            })
        }

        fn run(
            &self,
            _prepared: &PreparedDecompiler,
            _decompiler: &Path,
            _binary: &Path,
            output: &Path,
            _cancellation_token: &CancellationToken,
        ) -> eyre::Result<()> {
            self.runs.set(self.runs.get() + 1);
            let source = output.join("src/Example.java");
            fs::create_dir_all(source.parent().expect("source parent"))?;
            fs::write(source, "class Example {}")?;
            Ok(())
        }
    }

    #[test]
    fn runtime_identity_preserves_legacy_cache_and_adds_only_pinned_bytes() {
        let version = "openjdk version \"17.0.14\"";
        let mut java = ResolvedJava {
            executable: PathBuf::from("first-home/bin/java"),
            home: Some(PathBuf::from("first-home")),
            version_output: version.to_owned(),
            major_version: 17,
            selection: "legacy-discovery".to_owned(),
            pin_url: None,
            pin_sha512: None,
        };
        assert_eq!(decompile_runtime_identity(&java), version);
        java.pin_sha512 = Some("a".repeat(128));
        let first = decompile_runtime_identity(&java);
        java.home = Some(PathBuf::from("second-home"));
        java.executable = PathBuf::from("second-home/bin/java");
        assert_eq!(first, decompile_runtime_identity(&java));
        java.pin_sha512 = Some("b".repeat(128));
        assert_ne!(first, decompile_runtime_identity(&java));
        java.pin_sha512 = Some("a".repeat(128));
        java.version_output.push_str(" changed");
        assert_ne!(first, decompile_runtime_identity(&java));
    }

    #[test]
    fn fingerprint_includes_every_deterministic_input() {
        let binary = ContentHash::from_bytes(b"binary", ContentHashAlgorithm::Blake3);
        let decompiler = ContentHash::from_bytes(b"decompiler", ContentHashAlgorithm::Blake3);
        let first = decompile_fingerprint(binary, decompiler, "Java 17.0.1");
        assert_eq!(
            first,
            decompile_fingerprint(binary, decompiler, "Java 17.0.1")
        );
        assert_ne!(
            first,
            decompile_fingerprint(binary, decompiler, "Java 17.0.2")
        );
        assert_ne!(
            first,
            decompile_fingerprint(
                ContentHash::from_bytes(b"other", ContentHashAlgorithm::Blake3),
                decompiler,
                "Java 17.0.1"
            )
        );
    }

    #[test]
    fn decompiler_respects_the_inventory_jdk_catalog_without_ambient_fallback() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let (mut inventory, _) = fixture(CacheHome(cache.path().to_path_buf()));
        let mut document = ArtifactLockfileV4::from_v3(
            read_current(&inventory.original_input).expect("v3 fixture"),
        );
        document.jdk_pins = Some(vec![JdkPinV4 {
            major: 11,
            vendor: "JetBrains".to_owned(),
            version: "11.0.16".to_owned(),
            build: "b2043.64".to_owned(),
            flavor: "jbrsdk".to_owned(),
            artifacts: vec![JdkArtifactV4 {
                platform: "windows-x64".to_owned(),
                url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-11.0.16-windows-x64-b2043.64.zip".to_owned(),
                sha512: "a".repeat(128),
            }],
        }]);
        inventory.original_input = document.to_canonical_json().expect("v4 lockfile");

        let error = VineflowerRunner(&MinecraftToolchainEnvironment::default())
            .prepare(&inventory)
            .err()
            .expect("a v4 catalog without Java 17+ must fail closed");
        assert!(
            error
                .to_string()
                .contains("No exact JBRSDK pin for Java 17"),
            "{error:#}"
        );
    }

    #[test]
    fn completed_decompilation_is_idempotent_without_fetching_or_rerunning() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let (mut inventory, mut provider) = fixture(CacheHome(cache.path().to_path_buf()));
        prepare_artifacts(&mut inventory);
        let runner = FixtureRunner { runs: Cell::new(0) };
        provider.derived_checks.fingerprint = decompile_fingerprint(
            inventory.artifact_by_id("binary").unwrap().hash,
            inventory.artifact_by_id("decompiler").unwrap().hash,
            "fixture Java 17",
        );

        acquire_with_runner(
            &inventory,
            &provider,
            &CancellationToken::new(),
            &NeverFetcher,
            &runner,
        )
        .expect("first materialization");
        acquire_with_runner(
            &inventory,
            &provider,
            &CancellationToken::new(),
            &NeverFetcher,
            &runner,
        )
        .expect("second materialization reuses completed tree");

        let tree = inventory
            .local_path(&provider.derived_checks.tree_cache_path)
            .unwrap();
        assert_eq!(runner.runs.get(), 1);
        assert!(tree.join("src/Example.java").is_file());
        assert_eq!(
            fs::read_to_string(tree.join(FINGERPRINT_FILE)).unwrap(),
            format!(
                "{SEALED_FINGERPRINT_PREFIX}{}",
                provider.derived_checks.fingerprint
            )
        );
        assert!(tree.join(INVENTORY_FILE).is_file());
    }

    #[test]
    fn sealed_decompilation_rejects_changed_missing_and_extra_output_without_replacing_reader() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let (mut inventory, mut provider) = fixture(CacheHome(cache.path().to_path_buf()));
        prepare_artifacts(&mut inventory);
        let runner = FixtureRunner { runs: Cell::new(0) };
        provider.derived_checks.fingerprint = decompile_fingerprint(
            inventory.artifact_by_id("binary").unwrap().hash,
            inventory.artifact_by_id("decompiler").unwrap().hash,
            "fixture Java 17",
        );
        let token = CancellationToken::new();
        acquire_with_runner(&inventory, &provider, &token, &NeverFetcher, &runner).unwrap();
        let tree = inventory
            .local_path(&provider.derived_checks.tree_cache_path)
            .unwrap();
        let source = tree.join("src/Example.java");
        let original = fs::read(&source).unwrap();
        let held = fs::File::open(&source).unwrap();

        fs::write(&source, b"class Tampered {}").unwrap();
        assert!(!completed_tree_matches(
            &tree,
            &provider.derived_checks.fingerprint,
            &provider.declaration.roots
        ));
        let error = acquire_with_runner(&inventory, &provider, &token, &NeverFetcher, &runner)
            .expect_err("changed output must not be trusted or replace a live reader");
        assert!(error.to_string().contains("refusing to replace"));
        assert_eq!(fs::read(&source).unwrap(), b"class Tampered {}");
        assert!(held.metadata().unwrap().is_file());

        fs::write(&source, &original).unwrap();
        fs::write(tree.join("src/Unexpected.java"), b"class Unexpected {}").unwrap();
        assert!(!completed_tree_matches(
            &tree,
            &provider.derived_checks.fingerprint,
            &provider.declaration.roots
        ));
        fs::remove_file(tree.join("src/Unexpected.java")).unwrap();
        fs::remove_file(tree.join(INVENTORY_FILE)).unwrap();
        assert!(!completed_tree_matches(
            &tree,
            &provider.derived_checks.fingerprint,
            &provider.declaration.roots
        ));
    }

    #[test]
    fn rejects_a_runtime_that_does_not_match_the_locked_fingerprint() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let (mut inventory, provider) = fixture(CacheHome(cache.path().to_path_buf()));
        prepare_artifacts(&mut inventory);
        let runner = FixtureRunner { runs: Cell::new(0) };

        let error = acquire_with_runner(
            &inventory,
            &provider,
            &CancellationToken::new(),
            &NeverFetcher,
            &runner,
        )
        .expect_err("unlocked runtime must fail");

        assert!(error.to_string().contains("fingerprint mismatch"));
        assert_eq!(runner.runs.get(), 0);
    }

    #[test]
    fn incomplete_tree_with_a_live_reader_is_not_replaced() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let (mut inventory, mut provider) = fixture(CacheHome(cache.path().to_path_buf()));
        prepare_artifacts(&mut inventory);
        let runner = FixtureRunner { runs: Cell::new(0) };
        provider.derived_checks.fingerprint = decompile_fingerprint(
            inventory.artifact_by_id("binary").unwrap().hash,
            inventory.artifact_by_id("decompiler").unwrap().hash,
            "fixture Java 17",
        );
        let tree = inventory
            .local_path(&provider.derived_checks.tree_cache_path)
            .unwrap();
        fs::create_dir_all(tree.join("src")).unwrap();
        let source = tree.join("src/Example.java");
        fs::write(&source, b"class Existing {}").unwrap();
        let held = fs::File::open(&source).unwrap();

        let error = acquire_with_runner(
            &inventory,
            &provider,
            &CancellationToken::new(),
            &NeverFetcher,
            &runner,
        )
        .expect_err("incomplete published tree must not be replaced");
        assert!(error.to_string().contains("refusing to replace"));
        assert_eq!(runner.runs.get(), 1);
        assert_eq!(held.metadata().unwrap().len(), 17);
        assert_eq!(fs::read(&source).unwrap(), b"class Existing {}");
    }

    fn prepare_artifacts(inventory: &mut DependencyInventory) {
        let mut writes = Vec::new();
        for artifact in &mut inventory.lockfile.artifacts {
            if artifact.id == "binary" || artifact.id == "decompiler" {
                let bytes = artifact.id.as_bytes();
                artifact.hash = ContentHash::from_bytes(bytes, ContentHashAlgorithm::Blake3);
                writes.push((artifact.cache_path.clone(), bytes.to_vec()));
            }
        }
        for (cache_path, bytes) in writes {
            let path = inventory.local_path(&cache_path).unwrap();
            fs::create_dir_all(path.parent().expect("artifact parent")).unwrap();
            fs::write(path, bytes).unwrap();
        }
    }

    #[test]
    fn select_decompiler_java_major_prefers_lowest_pinned_major_at_least_17() {
        let pin = |major: u32| toolchain_lockfile_schema::version::v4::JdkPinV4 {
            major,
            vendor: "JetBrains".to_owned(),
            version: format!("{major}.0.0"),
            build: "b1".to_owned(),
            flavor: "jbrsdk".to_owned(),
            artifacts: Vec::new(),
        };
        assert_eq!(select_decompiler_java_major(None), 17);
        assert_eq!(select_decompiler_java_major(Some(&[])), 17);
        assert_eq!(select_decompiler_java_major(Some(&[pin(17)])), 17);
        assert_eq!(select_decompiler_java_major(Some(&[pin(21)])), 21);
        assert_eq!(select_decompiler_java_major(Some(&[pin(25)])), 25);
        assert_eq!(select_decompiler_java_major(Some(&[pin(25), pin(21)])), 21);
        assert_eq!(select_decompiler_java_major(Some(&[pin(11)])), 17);
    }

    fn fixture(cache_home: CacheHome) -> (DependencyInventory, DecompileSourceProviderV3) {
        let input = include_str!("../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        let mut lockfile = read_current(input).expect("v3 fixture");
        lockfile
            .artifacts
            .retain(|artifact| artifact.id != "binary" && artifact.id != "decompiler");
        for (id, cache_path) in [
            ("binary", "$sfm-cache/decompile-fixture/binary.jar"),
            ("decompiler", "$sfm-cache/decompile-fixture/decompiler.jar"),
        ] {
            lockfile.artifacts.push(ArtifactV3 {
                id: id.to_owned(),
                owner: None,
                purposes: Vec::new(),
                coordinate: None,
                repository_id: None,
                url: Some(format!("https://example.invalid/{id}.jar")),
                hash: ContentHash::from_bytes(b"placeholder", ContentHashAlgorithm::Blake3),
                cache_path: PathBuf::from(cache_path),
                provenance: ArtifactProvenanceV3::RemoteMaven,
                source_git: None,
                source_build: None,
                weak: None,
            });
        }
        let inventory = DependencyInventory {
            target: WorktreeTarget {
                branch: BranchName::from("1.19.2"),
                worktree_path: WorktreePath::from(PathBuf::from("fixture")),
                core: true,
                mc_version: None,
            },
            lockfile_path: PathBuf::from("fixture/sfm-toolchain.lock.json"),
            cache_home,
            original_input: input.to_owned(),
            lockfile,
        };
        let provider = DecompileSourceProviderV3 {
            id: "vineflower".to_owned(),
            declaration: DecompileSourceDeclarationV3 {
                roots: vec!["src".to_owned()],
            },
            derived_checks: DecompileSourceDerivedChecksV3 {
                binary_artifact_id: "binary".to_owned(),
                decompiler_artifact_id: "decompiler".to_owned(),
                fingerprint: "deliberately-wrong".to_owned(),
                tree_cache_path: PathBuf::from("$sfm-cache/decompile-fixture/tree"),
            },
        };
        (inventory, provider)
    }
}
