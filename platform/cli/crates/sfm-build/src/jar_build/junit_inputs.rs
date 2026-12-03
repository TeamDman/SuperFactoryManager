//! Lockfile-driven `JUnit` dependency resolution and preflight.
//!
//! Reads test classpath pins directly from each projection's unified schema-4
//! `sfm-toolchain.lock.json` and verifies them against the shared Maven cache.

use super::BuildOptions;
use super::BuildPlan;
use super::MavenCoordinate;
use super::maven_cache_path_for;
use crate::cancellation::CancellationToken;
use crate::jar_build;
use crate::paths::CacheHome;
use crate::source_projection;
use crate::source_projection::core_catalog::read_bounded_input;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use crate::source_projection::projection_name::ProjectionName;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3::ArtifactLockfileV3;
use facet::Facet;
use sfm_core::hash::ContentHash;
use std::collections::BTreeSet;
use std::fs;
use std::iter;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

const JUNIT_CONSOLE_COORDINATE: &str = "org.junit.platform:junit-platform-console-standalone:1.8.1";

const JUNIT_COMPILE_TRANSITIVES: &[&str] = &[
    "com.github.javaparser:javaparser-core:3.26.4",
    "com.google.errorprone:error_prone_annotations:2.36.0",
    "com.google.guava:failureaccess:1.0.2",
    "com.google.guava:guava:33.4.0-jre",
    "com.google.guava:listenablefuture:9999.0-empty-to-avoid-conflict-with-guava",
    "com.google.j2objc:j2objc-annotations:3.0.0",
    "net.sf.jopt-simple:jopt-simple:5.0.4",
    "org.apache.commons:commons-math3:3.6.1",
    "org.apiguardian:apiguardian-api:1.1.2",
    "org.checkerframework:checker-qual:3.43.0",
    "org.javassist:javassist:3.30.2-GA",
    "org.junit.platform:junit-platform-commons:1.8.1",
    "org.openjdk.jmh:jmh-generator-asm:1.37",
    "org.openjdk.jmh:jmh-generator-reflection:1.37",
    "org.opentest4j:opentest4j:1.2.0",
    "org.ow2.asm:asm:9.0",
];

const JUNIT_RUNTIME_TRANSITIVES: &[&str] = &[
    "org.apiguardian:apiguardian-api:1.1.2",
    "org.junit.platform:junit-platform-commons:1.8.1",
    "org.junit.platform:junit-platform-engine:1.8.1",
    "org.opentest4j:opentest4j:1.2.0",
];

fn sha256(bytes: &[u8]) -> String {
    source_projection::provenance::sha256(bytes)
        .trim_start_matches("sha256:")
        .to_owned()
}

/// SHA-256 identities of serialized JVM inputs, captured before launch.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct LaunchInputs {
    #[facet(rename = "runtime_classpath_sha256")]
    pub runtime_classpath: String,
    #[facet(rename = "argfile_sha256")]
    pub argfile: String,
    #[facet(rename = "working_directory_sha256")]
    pub working_directory: String,
}

impl LaunchInputs {
    fn capture(run_state_dir: &Path) -> eyre::Result<Self> {
        let classpath =
            read_bounded_input(run_state_dir, "testRuntimeClasspath.txt", 8 * 1024 * 1024)?;
        let argfile = read_bounded_input(run_state_dir, "junit.java.args", 8 * 1024 * 1024)?;
        let working_directory = read_bounded_input(
            run_state_dir,
            "junit-working-directory.json",
            8 * 1024 * 1024,
        )?;
        Ok(Self {
            runtime_classpath: sha256(&classpath),
            argfile: sha256(&argfile),
            working_directory: sha256(&working_directory),
        })
    }

    pub(in crate::jar_build::engine) fn capture_for_directory(
        run_state_dir: &Path,
        expected: &str,
    ) -> eyre::Result<Self> {
        let captured = Self::capture(run_state_dir)?;
        eyre::ensure!(
            captured.working_directory == expected.trim_start_matches("sha256:"),
            "JUnit working-directory record differs from the prepared launch"
        );
        Ok(captured)
    }

    pub(in crate::jar_build::engine) fn recheck(&self, run_state_dir: &Path) -> eyre::Result<()> {
        eyre::ensure!(
            *self == Self::capture(run_state_dir)?,
            "JUnit serialized launch inputs changed after admission; refusing Java effect or success receipt"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Facet)]
pub struct PreflightIssue {
    pub target_id: String,
    pub coordinate: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Facet)]
pub struct PreflightReport {
    pub schema: String,
    pub targets_checked: usize,
    pub artifacts_verified: usize,
    pub issues: Vec<PreflightIssue>,
    pub closure_complete: bool,
    pub elapsed_ms: u64,
}

/// Lightweight handle capturing preflighted `JUnit` cache root for a command.
#[derive(Debug)]
pub struct JunitAuthority {
    _cache: PathBuf,
}

impl JunitAuthority {
    /// # Errors
    /// Returns an error if the operation was cancelled.
    pub fn capture<'a>(
        repository: &Path,
        _projections: impl Iterator<Item = &'a str>,
        native_cache: Option<&Path>,
        cancel: &CancellationToken,
    ) -> eyre::Result<Option<Arc<Self>>> {
        cancel.bail_if_cancelled()?;
        let cache = super::catalog_native_cache_path(repository, native_cache)
            .join("minecraft-toolchain/maven");
        Ok(Some(Arc::new(Self { _cache: cache })))
    }
}

#[derive(Clone, Debug, Facet)]
pub(super) struct PreparedJunitInputs {
    pub schema: String,
    pub projection_key: String,
    compile_classpath: Vec<String>,
    runtime_classpath: Vec<String>,
    console_jar: String,
}

impl PreparedJunitInputs {
    pub(in crate::jar_build::engine) fn classpath(&self, compile: bool) -> Vec<PathBuf> {
        let list = if compile {
            &self.compile_classpath
        } else {
            &self.runtime_classpath
        };
        list.iter().map(PathBuf::from).collect()
    }

    pub(in crate::jar_build::engine) fn console(&self) -> PathBuf {
        PathBuf::from(&self.console_jar)
    }

    pub(in crate::jar_build::engine) fn recheck(
        plan: &BuildPlan,
        cancel: &CancellationToken,
    ) -> eyre::Result<()> {
        cancel.bail_if_cancelled()?;
        plan.recheck_named_inputs()?;
        plan.recheck_named_sdk()
    }
}

/// # Errors
/// Returns an error if the catalog or the local test artifact cache cannot be inspected.
pub fn preflight(
    repo: &Path,
    cancel: &CancellationToken,
    cache_home: &CacheHome,
) -> eyre::Result<PreflightReport> {
    let started = Instant::now();
    let maven_cache = super::common_toolchain_cache_dir(cache_home).join("maven");
    let mut issues = Vec::new();
    let mut verified_coords = BTreeSet::new();
    let mut targets_checked = 0usize;

    for (target, _) in SUPPORTED_TARGETS {
        cancel.bail_if_cancelled()?;
        let lock_path = repo
            .join("platform/minecraft/projections")
            .join(format!("sfm-4.35.0/mc-{target}"))
            .join("sfm-toolchain.lock.json");
        let raw = match fs::read_to_string(&lock_path) {
            Ok(raw) => raw,
            Err(error) => {
                issues.push(PreflightIssue {
                    target_id: target.to_owned(),
                    coordinate: None,
                    message: format!("failed to read {}: {error}", lock_path.display()),
                });
                continue;
            }
        };
        let lock = match toolchain_lockfile_schema::read_current(&raw) {
            Ok(lock) => lock,
            Err(error) => {
                issues.push(PreflightIssue {
                    target_id: target.to_owned(),
                    coordinate: None,
                    message: format!("invalid schema-4 lockfile: {error:#}"),
                });
                continue;
            }
        };
        targets_checked += 1;
        let coords = collect_test_coordinates(&lock)?;
        for coord in coords {
            cancel.bail_if_cancelled()?;
            if !verified_coords.insert(coord.clone()) {
                continue;
            }
            let Some(pin) = lock
                .artifacts
                .iter()
                .find(|a| a.coordinate.as_deref() == Some(coord.as_str()))
            else {
                issues.push(PreflightIssue {
                    target_id: target.to_owned(),
                    coordinate: Some(coord),
                    message: "missing pinned artifact in schema-4 lockfile".to_owned(),
                });
                continue;
            };
            let parsed = MavenCoordinate::parse(&coord)?;
            let path = maven_cache_path_for(&maven_cache, &parsed);
            match fs::read(&path) {
                Ok(bytes) => {
                    let actual = ContentHash::from_bytes(&bytes, pin.hash.algorithm);
                    if actual != pin.hash {
                        issues.push(PreflightIssue {
                            target_id: target.to_owned(),
                            coordinate: Some(coord),
                            message: format!(
                                "cached artifact hash mismatch: expected {}, got {actual}",
                                pin.hash
                            ),
                        });
                    }
                }
                Err(error) => {
                    issues.push(PreflightIssue {
                        target_id: target.to_owned(),
                        coordinate: Some(coord),
                        message: format!("missing cached artifact at {}: {error}", path.display()),
                    });
                }
            }
        }
    }

    let closure_complete = targets_checked == SUPPORTED_TARGETS.len() && issues.is_empty();
    Ok(PreflightReport {
        schema: "sfm:junit_dependency_preflight@2".to_owned(),
        targets_checked,
        artifacts_verified: verified_coords.len(),
        issues,
        closure_complete,
        elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

fn collect_test_coordinates(lock: &ArtifactLockfileV3) -> eyre::Result<Vec<String>> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for dep in super::project_v3_dependencies(lock)? {
        if dep.configuration.starts_with("test") && !dep.loader_managed() {
            let coord = dep.coordinate.to_string();
            if seen.insert(coord.clone()) {
                result.push(coord);
            }
        }
    }
    for coord in JUNIT_COMPILE_TRANSITIVES
        .iter()
        .chain(JUNIT_RUNTIME_TRANSITIVES.iter())
        .chain(iter::once(&JUNIT_CONSOLE_COORDINATE))
    {
        if lock
            .artifacts
            .iter()
            .any(|a| a.coordinate.as_deref() == Some(*coord))
            && seen.insert((*coord).to_owned())
        {
            result.push((*coord).to_owned());
        }
    }
    Ok(result)
}

pub(in crate::jar_build::engine) fn enforce_selected(
    options: &BuildOptions,
    cancel: &CancellationToken,
) -> eyre::Result<Option<Arc<JunitAuthority>>> {
    let jar_build::BuildSelection::Projection {
        repo_root,
        projections,
    } = &options.selection
    else {
        return Ok(None);
    };
    JunitAuthority::capture(
        repo_root.as_path(),
        projections.iter().map(ProjectionName::as_str),
        options.cache_root.as_deref(),
        cancel,
    )
}

pub(in crate::jar_build::engine) fn prepare_for_plan(
    plan: &BuildPlan,
    _options: &jar_build::RunTestOptions,
    cancel: &CancellationToken,
) -> eyre::Result<Option<PreparedJunitInputs>> {
    prepare_lockfile_junit_inputs(plan, cancel)
}

pub(in crate::jar_build::engine) fn prepare_for_compile_plan(
    plan: &BuildPlan,
    _options: &jar_build::RunTestOptions,
    cancel: &CancellationToken,
) -> eyre::Result<Option<PreparedJunitInputs>> {
    prepare_lockfile_junit_inputs(plan, cancel)
}

fn prepare_lockfile_junit_inputs(
    plan: &BuildPlan,
    cancel: &CancellationToken,
) -> eyre::Result<Option<PreparedJunitInputs>> {
    if !plan.identity.is_catalog_owned() {
        return Ok(None);
    }
    cancel.bail_if_cancelled()?;
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk()?;

    let resolver = plan.resolver(cancel)?;
    let dependencies = plan.parsed_dependencies()?;
    let lock = plan
        .lockfile
        .as_ref()
        .ok_or_else(|| eyre::eyre!("catalog JUnit plan has no locked artifact catalog"))?;

    let resolve_list = |configs: &[&str], transitives: &[&str]| -> eyre::Result<Vec<String>> {
        let mut seen = BTreeSet::new();
        let mut paths = Vec::new();
        for dep in &dependencies {
            if !dep.loader_managed() && configs.contains(&dep.configuration.as_str()) {
                let coord = dep.coordinate.to_string();
                if seen.insert(coord.clone()) {
                    let resolved_dependency =
                        resolver.resolve_dependency(&dep.configuration, &dep.coordinate)?;
                    paths.push(
                        resolved_dependency
                            .cache_path
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
        for coord in transitives {
            if lock
                .artifacts
                .iter()
                .any(|a| a.coordinate.as_deref() == Some(*coord))
                && seen.insert((*coord).to_owned())
            {
                let parsed = MavenCoordinate::parse(coord)?;
                let artifact = resolver.resolve_artifact(
                    super::ArtifactId::from(format!("junit-{}", paths.len())),
                    &parsed,
                    super::ArtifactPurpose::from("JUnit test classpath"),
                )?;
                paths.push(artifact.cache_path.to_string_lossy().into_owned());
            }
        }
        Ok(paths)
    };

    let compile_classpath = resolve_list(
        &["testImplementation", "testCompileOnly"],
        JUNIT_COMPILE_TRANSITIVES,
    )?;
    let runtime_classpath = resolve_list(
        &["testImplementation", "testRuntimeOnly"],
        JUNIT_RUNTIME_TRANSITIVES,
    )?;
    let console_coord = MavenCoordinate::parse(JUNIT_CONSOLE_COORDINATE)?;
    let console_jar = resolver
        .resolve_artifact(
            super::ArtifactId::from("junit-platform-console-standalone"),
            &console_coord,
            super::ArtifactPurpose::from("JUnit Platform ConsoleLauncher"),
        )?
        .cache_path
        .to_string_lossy()
        .into_owned();

    Ok(Some(PreparedJunitInputs {
        schema: "sfm:prepared_junit_dependency_inputs@2".to_owned(),
        projection_key: plan.target_label(),
        compile_classpath,
        runtime_classpath,
        console_jar,
    }))
}

#[derive(Debug, Facet)]
struct ExecutionReceipt {
    schema: String,
    projection_key: String,
    filter: Option<String>,
    summary: String,
    exit_status: String,
    runtime_classpath_sha256: String,
    argfile_sha256: String,
    working_directory_sha256: String,
}

pub(in crate::jar_build::engine) fn write_execution_receipt(
    _prepared: &PreparedJunitInputs,
    plan: &BuildPlan,
    options: &jar_build::RunTestOptions,
    output: &super::CancellableOutput,
    summary: String,
    launch_inputs: &LaunchInputs,
    output_path: &Path,
) -> eyre::Result<()> {
    let receipt = ExecutionReceipt {
        schema: "sfm:junit_dependency_execution@3".to_owned(),
        projection_key: plan.target_label(),
        filter: options.filter.clone(),
        summary,
        exit_status: output.status.to_string(),
        runtime_classpath_sha256: launch_inputs.runtime_classpath.clone(),
        argfile_sha256: launch_inputs.argfile.clone(),
        working_directory_sha256: launch_inputs.working_directory.clone(),
    };
    fs::write(output_path, facet_json::to_string_pretty(&receipt)?)?;
    Ok(())
}
