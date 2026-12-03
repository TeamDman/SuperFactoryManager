use super::projection_operation::ProjectionOperation;
use super::projection_operation::consume_projection_runtime;
use crate::artifact_lock::ArtifactLock;
use crate::jar_build::BuildMode;
use crate::jar_build::build_snapshot_receipt::BuildSnapshotReceipt;
use crate::jar_build::engine::compile::ensure_projection_smoke_supported;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::ForgeBuildHolds;
use crate::jar_build::engine::engine_run::finish_project_build;
use crate::jar_build::engine::jar::validate_named_native_build_target;
use crate::jar_build::engine::model::LoaderToolchainKind;
use std::time::Instant;

pub struct CompiledProjection<'a, 'plan> {
    pub(in crate::jar_build::engine) dry_run: bool,
    pub(in crate::jar_build::engine) context: &'a ExecutionContext<'plan>,
    pub(in crate::jar_build::engine) holds: ForgeBuildHolds,
    pub(in crate::jar_build::engine) lock: Option<ArtifactLock>,
    pub(in crate::jar_build::engine) snapshot: Option<BuildSnapshotReceipt>,
}

impl CompiledProjection<'_, '_> {
    /// # Errors
    /// Returns an error if the selected projection operation fails validation, compilation, or execution.
    pub fn invoke(&mut self, operation: ProjectionOperation<'_>) -> eyre::Result<()> {
        self.context.bail_if_cancelled()?;
        eyre::ensure!(
            self.lock.is_some(),
            "matrix build lock released at runtime handoff"
        );
        let plan = self.context.plan;
        if let ProjectionOperation::Build { mode, output_name } = operation {
            eyre::ensure!(
                matches!(mode, BuildMode::Build) && plan.output_name.as_deref() == output_name,
                "matrix packaging must match the prepared jar build request"
            );
            validate_named_native_build_target(plan, BuildTarget::Jar)?;
            return finish_project_build(self.context, BuildTarget::Jar, Instant::now());
        }
        validate_named_native_build_target(plan, BuildTarget::Run)?;
        if let ProjectionOperation::Run(request) = operation {
            ensure_projection_smoke_supported(
                request.action.kind(),
                plan.minecraft_dir.join("src/main/java/ca/teamdman/sfm/client/handler/SFMClientSmokeRunHarness.java").is_file(),
            )?;
        }
        let forge = plan.loader_toolchain.kind != LoaderToolchainKind::NeoGradleUserdev;
        consume_projection_runtime(
            self.dry_run,
            self.context,
            operation,
            &mut self.lock,
            forge.then_some(&mut self.holds),
            &mut self.snapshot,
        )
    }
}
