use super::materialize_source_build::prepare_source_build_checkout;
use super::source_build_process::run_source_build_process;
use crate::cancellation::CancellationToken;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
#[cfg(test)]
use crate::jar_build::engine::source_build_output;
use crate::jar_build::java_trust::JavaTrust;
#[cfg(test)]
use crate::jar_build::source_build_external_inputs::StagedGradleInputs;
#[cfg(test)]
use crate::jar_build::source_build_receipt::EXTERNAL_INPUTS_KEY;
use crate::jar_build::source_build_receipt::RECEIPT_KEY;
use sfm_lockfile::SourceBuildProvenance;
#[cfg(test)]
use sfm_lockfile::SourceBuildSystem;
use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use tracing::info;

pub(in crate::jar_build::engine) fn materialize_gradle_wrapper_source_build(
    trust_config: &JavaTrustConfig,
    cancellation_token: &CancellationToken,
    remote_url: &str,
    commit: &str,
    source_build: &SourceBuildProvenance,
    checkout_dir: &Path,
    repository_dir: &Path,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    if source_build.tasks.is_empty() {
        eyre::bail!("Source build for {remote_url}@{commit} has no Gradle tasks");
    }
    // A pinned producer is admitted through the resolver only after its full
    // external-read closure is enforced. Do not let a direct source-build
    // call bypass that boundary and run an unrestricted Gradle wrapper.
    eyre::ensure!(
        !source_build.environment.contains_key(RECEIPT_KEY),
        "producer-pinned Gradle source build requires a sealed external-read runner",
    );
    prepare_source_build_checkout(
        cancellation_token,
        remote_url,
        commit,
        checkout_dir,
        repository_dir,
    )?;
    cancellation_token.bail_if_cancelled()?;
    let wrapper = gradle_wrapper_path(checkout_dir)?;
    info!(target: ENGINE_TRACE_TARGET,
        remote = remote_url,
        commit,
        checkout = %checkout_dir.display(),
        tasks = ?source_build.tasks,
        output = %source_build.output_path.display(),
        "running source build"
    );
    let mut command = Command::new(wrapper);
    command
        .current_dir(checkout_dir)
        .arg("--no-daemon")
        .args(&source_build.tasks);
    for (key, value) in &source_build.environment {
        command.env(key, value);
    }
    let trust = trust_config.shared()?;
    if let Some(trust) = &trust {
        trust.apply_nested(&mut command)?;
    }
    let result = run_source_build_process(
        cancellation_token,
        &mut command,
        "source-build-gradle-wrapper",
    );
    JavaTrust::recheck_optional(trust.as_deref())?;
    result?;
    Ok(())
}

/// Tool paths are deliberately private: production construction must first
/// authenticate and extract the exact pinned Gradle and Java archives.
#[cfg(test)]
pub(in crate::jar_build::engine) struct VerifiedProducerToolchain {
    pub(in crate::jar_build::engine) gradle_executable: PathBuf,
    pub(in crate::jar_build::engine) java_home: PathBuf,
}

/// Run only after an invocation-owned Git tree has been materialized and the
/// pinned manifest has staged strict verification metadata. Returning the
/// lease keeps source and verified input handles alive through output copying.
#[cfg(test)]
pub(in crate::jar_build::engine) fn run_verified_gradle_source_build(
    trust_config: &JavaTrustConfig,
    cancellation_token: &CancellationToken,
    source_build: &SourceBuildProvenance,
    staged: StagedGradleInputs,
    tools: &VerifiedProducerToolchain,
) -> eyre::Result<StagedGradleInputs> {
    eyre::ensure!(
        matches!(&source_build.build_system, SourceBuildSystem::GradleWrapper)
            && !source_build.tasks.is_empty()
            && source_build.environment.contains_key(RECEIPT_KEY)
            && source_build.environment.contains_key(EXTERNAL_INPUTS_KEY),
        "verified Gradle invocation requires the pinned producer recipe and input manifest",
    );
    eyre::ensure!(
        tools.gradle_executable.is_file() && tools.java_home.is_dir(),
        "verified Gradle toolchain is incomplete",
    );
    eyre::ensure!(
        source_build.environment.keys().all(|key| matches!(
            key.as_str(),
            "BUILD_NUMBER" | RECEIPT_KEY | EXTERNAL_INPUTS_KEY
        )),
        "verified Gradle recipe contains an unexpected environment override"
    );
    cancellation_token.bail_if_cancelled()?;
    let mut command = Command::new(&tools.gradle_executable);
    command
        .env("GRADLE_USER_HOME", staged.gradle_home())
        .env("JAVA_HOME", &tools.java_home)
        .env_remove("GRADLE_OPTS")
        .env_remove("JAVA_TOOL_OPTIONS")
        .env_remove("JDK_JAVA_OPTIONS")
        .env_remove("CLASSPATH")
        .env_remove(RECEIPT_KEY)
        .env_remove(EXTERNAL_INPUTS_KEY)
        .arg("--no-daemon");
    staged.require_strict_offline(&mut command);
    command.args(&source_build.tasks);
    for (key, value) in &source_build.environment {
        if key != RECEIPT_KEY && key != EXTERNAL_INPUTS_KEY {
            command.env(key, value);
        }
    }
    let trust = trust_config.shared()?;
    if let Some(trust) = &trust {
        trust.apply_nested(&mut command)?;
    }
    let result = run_source_build_process(
        cancellation_token,
        &mut command,
        "source-build-verified-gradle",
    );
    JavaTrust::recheck_optional(trust.as_deref())?;
    result?;
    let output = source_build_output::resolve(staged.project_root(), &source_build.output_path)?;
    eyre::ensure!(
        output.is_file(),
        "verified Gradle source build omitted declared output"
    );
    Ok(staged)
}

fn gradle_wrapper_path(checkout_dir: &Path) -> eyre::Result<PathBuf> {
    #[cfg(windows)]
    let wrapper = checkout_dir.join("gradlew.bat");
    #[cfg(not(windows))]
    let wrapper = checkout_dir.join("gradlew");

    if !wrapper.is_file() {
        eyre::bail!(
            "Source build checkout {} does not contain {}",
            checkout_dir.display(),
            wrapper
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("gradlew")
        );
    }
    Ok(wrapper)
}
