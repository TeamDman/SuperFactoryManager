use super::super::BuildOptions;
use super::super::BuildPlan;
use super::CancellationToken;
use super::Path;
use super::PreparedJunitInputs;
use super::execution_receipt::ExecutionReceipt;
use super::identity;
use super::preflight;
use super::require_complete;
use super::sha256;
use crate::jar_build;
use crate::source_projection;
use std::fs::write;
use std::path::PathBuf;
use std::sync::Arc;

fn authority_target(key: &str) -> Option<&str> {
    let current = key.strip_prefix("sfm-4.35.0/mc-").filter(|version| {
        source_projection::projection_definition::SUPPORTED_TARGETS
            .iter()
            .any(|(target, _)| version == target)
    });
    current.or_else(|| super::historical::target(key))
}

/// The reviewed catalog and artifact closure selected for a single invocation.
#[derive(Debug)]
pub(crate) struct JunitAuthority {
    cache: PathBuf,
    report: super::PreflightReport,
}

impl JunitAuthority {
    pub(crate) fn capture<'a>(
        repository: &Path,
        projections: impl Iterator<Item = &'a str>,
        native_cache: Option<&Path>,
        cancel: &CancellationToken,
    ) -> eyre::Result<Option<Arc<Self>>> {
        let mut ids = projections
            .filter_map(authority_target)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return Ok(None);
        }
        let cache = super::super::catalog_native_cache_path(repository, native_cache)
            .join("minecraft-toolchain/maven");
        let report = preflight::run(repository, &cache, Some(&ids), cancel)?;
        Ok(Some(Arc::new(Self { cache, report })))
    }

    fn for_plan(&self, plan: &BuildPlan, version: &str) -> eyre::Result<super::PreflightReport> {
        eyre::ensure!(
            dunce::simplified(&self.cache) == dunce::simplified(&plan.maven_cache_dir),
            "JUnit authority was admitted from a different Maven cache"
        );
        self.report.observed.recheck()?;
        let mut report = self.report.clone();
        report.targets.retain(|target| target.target_id == version);
        report.issues.retain(|issue| {
            issue.target_ids.is_empty() || issue.target_ids.iter().any(|id| id == version)
        });
        report.closure_complete = report.issues.is_empty()
            && matches!(report.targets.as_slice(), [target] if target.closure_complete);
        require_complete(&report)?;
        let target = &report.targets[0];
        report.artifacts.retain(|artifact| {
            target
                .selected_pins
                .iter()
                .chain(&target.production_base_witnesses)
                .any(|pin| pin.coordinate == artifact.coordinate)
        });
        Ok(report)
    }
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
    let authority = JunitAuthority::capture(
        repo_root.as_path(),
        projections.iter().map(|projection| projection.as_str()),
        options.cache_root.as_deref(),
        cancel,
    )?;
    if let Some(authority) = &authority {
        require_complete(&authority.report)?;
    }
    Ok(authority)
}

pub(in crate::jar_build::engine) fn prepare_for_plan(
    plan: &BuildPlan,
    options: &jar_build::RunTestOptions,
    cancel: &CancellationToken,
) -> eyre::Result<Option<PreparedJunitInputs>> {
    let key = plan.target_label();
    let Some(version) = authority_target(&key).filter(|_| plan.identity.is_catalog_owned()) else {
        return Ok(None);
    };
    let historical = super::historical::target(&key).is_some();
    if historical {
        super::historical::verify_owner(plan)?;
    }
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk()?;
    let mut report = if let Some(authority) = &options.authority {
        authority.for_plan(plan, version)?
    } else {
        preflight::run(
            plan.repository_root(),
            &plan.maven_cache_dir,
            Some(&[version.to_owned()]),
            cancel,
        )?
    };
    require_complete(&report)?;
    let target = report.targets.remove(0);
    verify_roots(plan, &target)?;
    let owner = plan
        .named_project()
        .ok_or_else(|| eyre::eyre!("Catalog JUnit plan has no named project owner"))?
        .project()
        .receipt();
    let source_snapshot_identity = if historical {
        super::historical::bind_identity(plan, &target)?
    } else {
        identity(owner)?
    };
    let mut prepared = PreparedJunitInputs {
        schema: "sfm:prepared_junit_dependency_inputs@1".to_owned(),
        identity: String::new(),
        target,
        source_snapshot_identity,
        java_identity: plan.java.cache_identity(),
        cli_sha256: options.executable.receipt_sha256()?.to_owned(),
        test_source_lock_sha256: report.test_source_lock_sha256,
        test_provenance_sha256: report.test_provenance_sha256,
        configuration_sha256: report.configuration_sha256,
        artifacts: report.artifacts,
        observed: report.observed,
        annotation_processing_enabled: false,
    };
    prepared.identity = identity(&prepared)?;
    Ok(Some(prepared))
}

pub(super) fn verify_roots(
    plan: &BuildPlan,
    target: &super::target_report::TargetReport,
) -> eyre::Result<()> {
    let actual_roots: Vec<_> = plan
        .parsed_dependencies()?
        .iter()
        .filter(|d| d.configuration.starts_with("test"))
        .map(|d| (d.configuration.clone(), d.coordinate.to_string()))
        .collect();
    let expected_roots: Vec<_> = target
        .ordered_test_roots
        .iter()
        .map(|r| (r.configuration.clone(), r.coordinate.clone()))
        .collect();
    let mut actual_sorted = actual_roots;
    actual_sorted.sort();
    let mut expected_sorted = expected_roots;
    expected_sorted.sort();
    eyre::ensure!(
        actual_sorted == expected_sorted,
        "prepared JUnit roots differ from the frozen project roles"
    );
    Ok(())
}

impl PreparedJunitInputs {
    pub(in crate::jar_build::engine) fn verify_base_classpath(
        &self,
        base: &[PathBuf],
    ) -> eyre::Result<()> {
        for witness in &self.target.production_base_witnesses {
            let artifact = self
                .artifacts
                .iter()
                .find(|a| a.coordinate == witness.coordinate)
                .ok_or_else(|| {
                    eyre::eyre!(
                        "verified production base witness absent: {}",
                        witness.coordinate
                    )
                })?;
            eyre::ensure!(
                base.contains(&PathBuf::from(&artifact.cache_path)),
                "required production base witness missing from actual base classpath: {}",
                witness.coordinate
            );
        }
        Ok(())
    }

    pub(in crate::jar_build::engine) fn classpath(
        &self,
        compile: bool,
    ) -> eyre::Result<Vec<PathBuf>> {
        let bindings = if compile {
            &self.target.classpath_bindings.compile
        } else {
            &self.target.classpath_bindings.runtime
        };
        bindings
            .iter()
            .map(|coordinate| {
                self.artifacts
                    .iter()
                    .find(|a| a.coordinate == *coordinate)
                    .map(|a| PathBuf::from(&a.cache_path))
                    .ok_or_else(|| {
                        eyre::eyre!("ordered JUnit binding has no verified artifact: {coordinate}")
                    })
            })
            .collect()
    }

    pub(in crate::jar_build::engine) fn console(&self) -> eyre::Result<PathBuf> {
        self.artifacts
            .iter()
            .find(|a| a.coordinate == "org.junit.platform:junit-platform-console-standalone:1.8.1")
            .map(|a| PathBuf::from(&a.cache_path))
            .ok_or_else(|| eyre::eyre!("reviewed JUnit console pin absent"))
    }

    pub(in crate::jar_build::engine) fn with_rechecked<T>(
        &self,
        plan: &BuildPlan,
        cancel: &CancellationToken,
        effect: impl FnOnce() -> eyre::Result<T>,
    ) -> eyre::Result<T> {
        cancel.bail_if_cancelled()?;
        plan.recheck_named_inputs()?;
        plan.recheck_named_sdk()?;
        self.observed.recheck()?;
        let result = effect()?;
        self.observed.recheck()?;
        Ok(result)
    }

    pub(in crate::jar_build::engine) fn recheck(
        &self,
        plan: &BuildPlan,
        cancel: &CancellationToken,
    ) -> eyre::Result<()> {
        self.with_rechecked(plan, cancel, || Ok(()))
    }
}

pub(in crate::jar_build::engine) fn write_execution_receipt(
    prepared: &PreparedJunitInputs,
    plan: &BuildPlan,
    options: &jar_build::RunTestOptions,
    output: &super::super::CancellableOutput,
    summary: String,
    launch_inputs: &super::launch_inputs::LaunchInputs,
    output_path: &Path,
) -> eyre::Result<()> {
    let receipt = ExecutionReceipt {
        schema: "sfm:junit_dependency_execution@2".to_owned(),
        preparation_identity: prepared.identity.clone(),
        projection_key: plan.target_label(),
        cli_sha256: prepared.cli_sha256.clone(),
        java_identity: prepared.java_identity.clone(),
        filter: options.filter.clone(),
        summary,
        exit_status: output.status.to_string(),
        raw_stdout_sha256: sha256(&output.stdout),
        raw_stderr_sha256: sha256(&output.stderr),
        runtime_classpath_sha256: launch_inputs.runtime_classpath.clone(),
        argfile_sha256: launch_inputs.argfile.clone(),
        working_directory_sha256: launch_inputs.working_directory.clone(),
        scope: "generated_projection_headless_junit; packaged_candidate_runtime_not_inferred"
            .to_owned(),
    };
    write(output_path, facet_json::to_string_pretty(&receipt)?)?;
    Ok(())
}

// The actual optional-test javac subprocess and the mutation regression share
// this small gate. A fresh valid admission may not replace the original one.
#[cfg(test)]
pub(super) fn checked_effect<T>(
    expected_identity: &str,
    verify: impl FnOnce() -> eyre::Result<String>,
    effect: impl FnOnce() -> eyre::Result<T>,
) -> eyre::Result<T> {
    let current_identity = verify()?;
    eyre::ensure!(
        expected_identity == current_identity,
        "prepared JUnit inputs changed before Java effects"
    );
    effect()
}
