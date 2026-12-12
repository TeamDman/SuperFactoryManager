use super::compiled_projection::CompiledProjection;
use super::projection_operation::ProjectionOperation;
use super::projection_operation::checked_projection_identity;
use super::projection_operation::execute_checked_projection;
use super::projection_operation::preflight_projection_jar_output;
use super::projection_operation::prepare_projection_planning;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildExecutionOptions;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::compile::BuildProjectIdentity;
use crate::jar_build::engine::compile::NativePlanningOptions;
use crate::jar_build::engine::compile::resolve_native_cache_path;
use crate::jar_build::engine::compile::with_named_neoform_compile_context;
use crate::jar_build::engine::engine_mappings_compare_artifacts::print_plan_summary;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_last_plan_output;
use crate::jar_build::engine::engine_plan::create_plan_for_project;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::ForgeBuildHolds;
use crate::jar_build::engine::engine_run::execute_build_with_context;
use crate::jar_build::engine::engine_run::prepare_project_compile;
use crate::jar_build::engine::model::LoaderToolchainKind;
use crate::jar_build::engine::targets::acquire_build_cache_lock;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use std::time::Instant;

/// One target's checked source/recipe and admitted cache/JDK, held by its matrix lane.
pub struct PreparedProjection {
    pub(in crate::jar_build::engine) key: String,
    execution: BuildExecutionOptions,
    pub(in crate::jar_build::engine) identity: BuildProjectIdentity,
    pub(in crate::jar_build::engine) planning: NativePlanningOptions,
}

impl PreparedProjection {
    /// # Errors
    /// Returns an error if the checkout or requested projection cannot be resolved.
    pub fn new(
        metadata: &CatalogProjectMetadata,
        key: &str,
        options: &ProjectBuildOptions,
        invocation: &InvocationContext,
        skip_source_checks: bool,
        reuse_named_candidate: bool,
        cancellation: &CancellationToken,
    ) -> eyre::Result<Self> {
        cancellation.bail_if_cancelled()?;
        let identity = checked_projection_identity(metadata, key, skip_source_checks)?;
        let cache_root = resolve_native_cache_path(
            metadata.catalog.repo_root.as_path(),
            options.cache.root.as_deref(),
            invocation.cache_home.as_ref(),
        );
        let mut planning =
            prepare_projection_planning(options, invocation, &cache_root, &identity, cancellation)?;
        planning.reuse_named_candidate = reuse_named_candidate && identity.is_catalog_release();
        Ok(Self {
            key: key.to_owned(),
            execution: options.execution,
            identity,
            planning,
        })
    }

    /// Reuse compile outputs and their loader/input guards across a target lane.
    /// The caller records each operation independently while the session is borrowed.
    #[tracing::instrument(target = "sfm_build::jar_build::engine", level = "info", skip_all, fields(projection = %self.key))]
    /// # Errors
    /// Returns an error if the compiled inputs cannot be checked or the continuation fails.
    pub fn with_compiled<T>(
        &self,
        output_name: Option<&str>,
        cancellation: &CancellationToken,
        consume: impl FnOnce(&mut CompiledProjection<'_, '_>) -> T,
    ) -> eyre::Result<T> {
        cancellation.bail_if_cancelled()?;
        let started = Instant::now();
        let mut planning = self.planning.clone();
        planning.output_name = output_name.map(str::to_owned);
        let plan = create_plan_for_project(&planning, &self.identity, cancellation)?;
        let lock = acquire_build_cache_lock(
            self.execution.wait_for_build_lock,
            &plan,
            "matrix projection",
        )?;
        write_last_plan_output(&plan)?;
        print_plan_summary(&plan);
        let context = ExecutionContext::new(&plan, cancellation.clone())?;
        let open = |held_context: &ExecutionContext<'_>, holds| {
            tracing::info!(target: ENGINE_TRACE_TARGET,
                phase = "matrix_shared_compile",
                projection = %self.key,
                elapsed_ms = started.elapsed().as_millis(),
                "shared project compilation ready"
            );
            let mut compiled = CompiledProjection {
                dry_run: self.execution.dry_run,
                context: held_context,
                holds,
                lock: Some(lock),
                snapshot: None,
            };
            Ok(consume(&mut compiled))
        };
        if plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
            with_named_neoform_compile_context(&context, |held| {
                let remaps = prepare_project_compile(held, BuildTarget::Compile)?;
                open(
                    held,
                    ForgeBuildHolds {
                        dependency_remaps: remaps,
                        ..Default::default()
                    },
                )
            })
        } else {
            let holds = execute_build_with_context(
                &plan,
                &context,
                self.execution.explain_rebuild,
                BuildTarget::Compile,
                cancellation,
            )?;
            open(&context, holds)
        }
    }

    /// # Errors
    /// Returns an error if the selected projection operation fails validation, compilation, or execution.
    pub fn invoke(
        &self,
        operation: ProjectionOperation<'_>,
        cancellation: &CancellationToken,
    ) -> eyre::Result<()> {
        cancellation.bail_if_cancelled()?;
        preflight_projection_jar_output(operation, 1)?;
        execute_checked_projection(
            self.execution,
            &self.key,
            operation,
            cancellation,
            self.identity.clone(),
            |_| Ok(self.planning.clone()),
        )?;
        Ok(())
    }
}
