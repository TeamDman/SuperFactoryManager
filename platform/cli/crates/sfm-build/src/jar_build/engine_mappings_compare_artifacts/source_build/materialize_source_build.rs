use super::cargo_source_build::materialize_cargo_source_build;
use super::gradle_source_build::materialize_gradle_wrapper_source_build;
use crate::cancellation::CancellationToken;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::engine::MavenCoordinate;
use crate::jar_build::engine::SourceBuildCheckout;
use crate::jar_build::vox_producer_contract;
use crate::source_git::materialize_source_build_checkout;
use sfm_lockfile::SourceBuildProvenance;
use sfm_lockfile::SourceBuildSystem;
#[cfg(test)]
use std::collections::BTreeMap;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn is_vox_java_cargo_source(
    source_root: &Path,
    coordinate: &MavenCoordinate,
    source_relative_path: &Path,
) -> bool {
    coordinate.group == "org.facet"
        && coordinate.artifact == "vox-java"
        && source_root.join("Cargo.toml").is_file()
        && source_root
            .join("vox")
            .join("xtask")
            .join("Cargo.toml")
            .is_file()
        && source_relative_path
            == Path::new("vox")
                .join("java")
                .join("target")
                .join(format!("vox-java-{}.jar", coordinate.version))
}

pub(in crate::jar_build::engine) fn explicit_source_build_task(
    coordinate: &MavenCoordinate,
) -> String {
    coordinate.classifier.as_ref().map_or_else(
        || "jar".to_string(),
        |classifier| format!("{classifier}Jar"),
    )
}

pub(in crate::jar_build::engine) fn explicit_source_build_number(
    coordinate: &MavenCoordinate,
) -> Option<String> {
    if coordinate.group != "mekanism" || coordinate.artifact != "Mekanism" {
        return None;
    }
    let (_, basic_version) = coordinate.version.rsplit_once('-')?;
    let (_, build_number) = basic_version.rsplit_once('.')?;
    build_number
        .chars()
        .all(|character| character.is_ascii_digit())
        .then(|| build_number.to_string())
}

pub(in crate::jar_build::engine) fn materialize_source_build(
    host: &MinecraftToolchainEnvironment,
    trust_config: &JavaTrustConfig,
    cancellation_token: &CancellationToken,
    checkout: SourceBuildCheckout<'_>,
    coordinate: &MavenCoordinate,
    cache_dir: &Path,
    source_build: &SourceBuildProvenance,
) -> eyre::Result<()> {
    let SourceBuildCheckout {
        remote_url,
        commit,
        checkout_dir,
        repository_dir,
    } = checkout;
    vox_producer_contract::require_dispatch(
        &coordinate.to_string(),
        &source_build.environment,
        source_build.build_system == SourceBuildSystem::CargoCommand,
    )
    .map_err(|error| eyre::eyre!(error))?;
    match source_build.build_system {
        SourceBuildSystem::GradleWrapper => materialize_gradle_wrapper_source_build(
            trust_config,
            cancellation_token,
            remote_url,
            commit,
            source_build,
            checkout_dir,
            repository_dir,
        ),
        SourceBuildSystem::CargoCommand => materialize_cargo_source_build(
            host,
            trust_config,
            cancellation_token,
            checkout,
            coordinate,
            cache_dir,
            source_build,
        ),
    }
}

#[cfg(test)]
#[test]
fn protected_vox_gradle_dispatch_refuses_before_checkout_or_sdk_effects() -> eyre::Result<()> {
    let root = tempfile::tempdir()?;
    let coordinate = MavenCoordinate::parse(vox_producer_contract::COORDINATE)?;
    let cancellation = CancellationToken::new();
    for declared in [false, true] {
        let mut environment = BTreeMap::new();
        if declared {
            environment.insert(
                vox_producer_contract::LEGACY_KEY.to_owned(),
                vox_producer_contract::WINDOWS_RUNTIME.to_owned(),
            );
        }
        let source = SourceBuildProvenance {
            build_system: SourceBuildSystem::GradleWrapper,
            tasks: vec!["must-not-run".to_owned()],
            environment,
            output_path: PathBuf::from("java/target/teamy-vox-java-0.10.0-rc.7.jar"),
        };
        let error = materialize_source_build(
            &MinecraftToolchainEnvironment::default(),
            &JavaTrustConfig::default(),
            &cancellation,
            SourceBuildCheckout {
                remote_url: vox_producer_contract::REMOTE,
                commit: vox_producer_contract::COMMIT,
                checkout_dir: &root.path().join("checkout"),
                repository_dir: &root.path().join("repository"),
            },
            &coordinate,
            &root.path().join("cache"),
            &source,
        )
        .expect_err("a protected Vox recipe cannot dispatch to Gradle");
        assert!(
            error
                .to_string()
                .contains("exact Cargo build system before dispatch")
        );
        assert!(root.path().read_dir()?.next().is_none());
    }
    Ok(())
}

pub(super) fn prepare_source_build_checkout(
    cancellation_token: &CancellationToken,
    remote_url: &str,
    commit: &str,
    checkout_dir: &Path,
    repository_dir: &Path,
) -> eyre::Result<()> {
    materialize_source_build_checkout(
        remote_url,
        repository_dir,
        commit,
        checkout_dir,
        cancellation_token,
    )
}
