#[cfg(all(test, windows))]
use super::build_project_identity::BuildProjectIdentity;
#[cfg(all(test, windows))]
use super::named_compile::selected_named_cache_owner;
#[cfg(all(test, windows))]
use super::named_compile_options::NamedCompileOptions;
use super::sdk_availability::SdkAvailability;
#[cfg(all(test, windows))]
use crate::branch_targets::BranchName;
use crate::cancellation::CancellationToken;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::engine::projection::refuse_named_sdk_jvm_overrides;
#[cfg(windows)]
use crate::jar_build::local_dependency_cache::lease_artifact_ancestors;
use crate::jdk;
use crate::jdk::JdkSource;
use crate::jdk_artifact_cache;
use crate::source_projection;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use eyre::Context;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// A selected lock-pinned JBR and its held native-root/SDK reader capability.
/// The ordinary cache-root path remains for explicit SDKs and unpinned locks.
#[derive(Debug)]
pub struct NamedPinnedSdk {
    pub(in crate::jar_build::engine) owner: Arc<native_cache_root::NativeCacheRoot>,
    pub(in crate::jar_build::engine) repository: PathBuf,
    pub(in crate::jar_build::engine) source_project: PathBuf,
    pub(in crate::jar_build::engine) pin: JdkPinV4,
    pub(in crate::jar_build::engine) artifact: JdkArtifactV4,
    pub(in crate::jar_build::engine) home: PathBuf,
}

impl NamedPinnedSdk {
    #[must_use]
    pub fn home(&self) -> &Path {
        &self.home
    }

    #[must_use]
    pub fn cache_root(&self) -> &Path {
        self.owner.path()
    }

    pub(in crate::jar_build::engine) fn owner(&self) -> Arc<native_cache_root::NativeCacheRoot> {
        Arc::clone(&self.owner)
    }

    pub(in crate::jar_build::engine) fn spec_identity(&self) -> String {
        let mut evidence = format!("sfm:pinned_jbrsdk_spec@1\nmajor={}\n", self.pin.major);
        for field in [
            self.pin.vendor.as_str(),
            self.pin.version.as_str(),
            self.pin.build.as_str(),
            self.pin.flavor.as_str(),
            self.artifact.platform.as_str(),
            self.artifact.url.as_str(),
            self.artifact.sha512.as_str(),
        ] {
            // Length prefixes keep the identity unambiguous without depending
            // on a host path, local preference, or non-selected platforms.
            let _ = writeln!(evidence, "{}:{field}", field.len());
        }
        source_projection::provenance::sha256(evidence.as_bytes())
    }

    pub(in crate::jar_build::engine) fn recheck(
        &self,
        cancellation: &CancellationToken,
    ) -> eyre::Result<()> {
        self.owner.recheck_verified_pinned_sdk(cancellation)
    }

    /// # Errors
    /// Returns an error if the selected lockfile changed or cannot be rechecked.
    pub fn recheck_lock(
        &self,
        lockfile: &Path,
        required_major: u32,
        cancellation: &CancellationToken,
    ) -> eyre::Result<()> {
        let input = fs::read_to_string(lockfile)?;
        let pins = toolchain_lockfile_schema::read_jdk_pins(&input)?
            .ok_or_else(|| eyre::eyre!("Selected JBRSDK pin disappeared from projection lock"))?;
        let platform = jdk::host_jbrsdk_platform().unwrap_or("unsupported-host");
        let JdkSource::Pinned { pin, artifact } =
            jdk::select_jdk_source(None, Some(&pins), required_major, platform)?
        else {
            eyre::bail!("Selected JBRSDK pin disappeared from projection lock");
        };
        eyre::ensure!(
            pin == &self.pin && artifact == &self.artifact,
            "Selected JBRSDK pin changed after native admission"
        );
        self.recheck(cancellation)
    }
}

fn trace_warm_sdk_stage(phase: &str, started: Instant) {
    tracing::info!(target: ENGINE_TRACE_TARGET,
        phase,
        elapsed_ms = started.elapsed().as_millis(),
        "warm_run_stage"
    );
}

/// # Errors
/// Returns an error if the locked SDK cannot be resolved or its identity does not match.
pub fn select_named_pinned_sdk(
    host: &MinecraftToolchainEnvironment,
    root: &Path,
    repository: &Path,
    source_project: &Path,
    required_major: u32,
    availability: SdkAvailability<'_>,
    cancellation: &CancellationToken,
) -> eyre::Result<Option<Arc<NamedPinnedSdk>>> {
    let parsed_pins;
    let pins = match availability {
        SdkAvailability::InstallIfMissing => {
            parsed_pins = read_named_sdk_pins(source_project)?;
            parsed_pins.as_deref()
        }
        SdkAvailability::ExistingOnly(pins) => pins,
    };
    let Some(pins) = pins else {
        return Ok(None);
    };
    let platform = jdk::host_jbrsdk_platform().unwrap_or("unsupported-host");
    let JdkSource::Pinned { pin, artifact } =
        jdk::select_jdk_source(None, Some(pins), required_major, platform)?
    else {
        eyre::bail!("Selected lock has no exact pinned JBRSDK");
    };
    #[cfg(windows)]
    let cache = root.join("minecraft-toolchain/jbrsdk");
    #[cfg(windows)]
    let _existing = match availability {
        SdkAvailability::ExistingOnly(_) => Some((
            lease_artifact_ancestors(&cache.join("archives"))?,
            lease_artifact_ancestors(&cache.join("installs"))?,
        )),
        SdkAvailability::InstallIfMissing => None,
    };
    let root_owner = native_cache_root::NativeCacheRoot::acquire_for_source(
        root,
        repository,
        source_project,
        cancellation,
    )?;
    let image_started = Instant::now();
    let mut image = match availability {
        SdkAvailability::InstallIfMissing => {
            let cache = root_owner.prepare_directory("minecraft-toolchain/jbrsdk", cancellation)?;
            jdk_artifact_cache::acquire_verified_pinned_jbrsdk_zip(pin, artifact, &cache, false)?
        }
        #[cfg(windows)]
        SdkAvailability::ExistingOnly(_) => {
            jdk_artifact_cache::open_existing_pinned_jbrsdk(pin, artifact, &cache)?
        }
        #[cfg(not(windows))]
        SdkAvailability::ExistingOnly(_) => {
            eyre::bail!("Checking installed Forge SDKs requires Windows")
        }
    };
    trace_warm_sdk_stage("warm_sdk_acquire_image", image_started);
    let preflight_started = Instant::now();
    native_cache_root::NativeCacheRoot::preflight_for_verified_pinned_sdk(
        root,
        repository,
        source_project,
        &mut image,
        pin,
        artifact,
    )?;
    trace_warm_sdk_stage("warm_sdk_root_preflight", preflight_started);
    let home = image.home().to_path_buf();
    let owner_started = Instant::now();
    let owner = native_cache_root::NativeCacheRoot::acquire_for_verified_pinned_sdk(
        root,
        repository,
        source_project,
        image,
        pin,
        artifact,
        cancellation,
    )?;
    trace_warm_sdk_stage("warm_sdk_owner_capture", owner_started);
    refuse_named_sdk_jvm_overrides(|name| host.value(name))?;
    let resolved = jdk::resolve_pinned_java_from_verified_home(host, &home, pin, artifact)?;
    eyre::ensure!(
        resolved.home.as_deref() == Some(home.as_path()),
        "Selected pinned JBRSDK home differs from the held native-root SDK"
    );
    let selected = Arc::new(NamedPinnedSdk {
        owner,
        repository: repository.to_path_buf(),
        source_project: source_project.to_path_buf(),
        pin: pin.clone(),
        artifact: artifact.clone(),
        home,
    });
    let final_started = Instant::now();
    if matches!(availability, SdkAvailability::InstallIfMissing) {
        selected.recheck_lock(
            &source_project.join("sfm-toolchain.lock.json"),
            required_major,
            cancellation,
        )?;
    }
    trace_warm_sdk_stage("warm_sdk_selection_recheck", final_started);
    Ok(Some(selected))
}

fn read_named_sdk_pins(source_project: &Path) -> eyre::Result<Option<Vec<JdkPinV4>>> {
    let lockfile = source_project.join("sfm-toolchain.lock.json");
    let input = fs::read_to_string(&lockfile).wrap_err_with(|| {
        format!(
            "Cannot select the projection's pinned JBRSDK without {}",
            lockfile.display()
        )
    })?;
    toolchain_lockfile_schema::read_jdk_pins(&input)
}

#[cfg(all(test, windows))]
mod named_pinned_sdk_selection_tests {
    use super::*;
    use crate::jar_build::JavaTrustConfig;
    use crate::jdk::select_jdk_source;

    #[test]
    fn changed_lock_pin_and_wrong_root_fail_before_reuse() -> eyre::Result<()> {
        let temporary = tempfile::tempdir()?;
        let repository = dunce::canonicalize(temporary.path())?.join("repository");
        let source = repository.join("platform").join("minecraft");
        fs::create_dir_all(&source)?;
        let root = repository.join("sfm-toolchain-data");
        let cancellation = CancellationToken::new();
        let owner = native_cache_root::NativeCacheRoot::acquire_for_source(
            &root,
            &repository,
            &source,
            &cancellation,
        )?;
        let lockfile = source.join("sfm-toolchain.lock.json");
        let input =
            include_str!("../../../../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        fs::write(&lockfile, input)?;
        let pins = toolchain_lockfile_schema::read_jdk_pins(input)?
            .ok_or_else(|| eyre::eyre!("SDK fixture has no pins"))?;
        let JdkSource::Pinned { pin, artifact } =
            select_jdk_source(None, Some(&pins), 17, "windows-x64")?
        else {
            eyre::bail!("SDK fixture has no Windows Java 17 pin");
        };
        let selected = Arc::new(NamedPinnedSdk {
            owner,
            repository: repository.clone(),
            source_project: source,
            pin: pin.clone(),
            artifact: artifact.clone(),
            home: root.join("synthetic-sdk-not-admitted"),
        });
        let identity = BuildProjectIdentity::Worktree {
            branch: BranchName::from("1.19.2"),
            root: repository,
        };
        let wrong_root = NamedCompileOptions {
            cache_home: None,
            host: MinecraftToolchainEnvironment::default(),
            java_trust: JavaTrustConfig::default(),
            java_home: selected.home().to_path_buf(),
            cache_root: Some(root.join("wrong-root")),
            pinned_sdk: Some(Arc::clone(&selected)),
            isolated_project_cache: None,
            rebuild_shared_mcp: false,
            explain_rebuild: false,
            wait_for_build_lock: false,
        };
        assert!(
            selected_named_cache_owner(&wrong_root, &identity, &cancellation)
                .unwrap_err()
                .to_string()
                .contains("differs from its selected owner")
        );
        let mut changed_pin = selected.pin.clone();
        changed_pin.version.push_str("-different");
        let changed = NamedPinnedSdk {
            owner: Arc::clone(&selected.owner),
            repository: selected.repository.clone(),
            source_project: selected.source_project.clone(),
            pin: changed_pin,
            artifact: selected.artifact.clone(),
            home: selected.home.clone(),
        };
        assert!(
            changed
                .recheck_lock(&lockfile, 17, &cancellation)
                .unwrap_err()
                .to_string()
                .contains("pin changed")
        );
        fs::write(&lockfile, b"changed lock bytes")?;
        assert!(selected.recheck_lock(&lockfile, 17, &cancellation).is_err());
        Ok(())
    }
}
