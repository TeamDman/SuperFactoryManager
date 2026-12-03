use super::context_state::ContextState;
use eyre::Result;
use sfm_build::jar_build::engine::PreparedProjection;
use sfm_core::cancellation::CancellationToken;
use std::cell::OnceCell;

pub(super) struct TargetPipeline<'a> {
    pub(super) key: &'a str,
    native: OnceCell<Result<PreparedProjection, String>>,
}

impl<'a> TargetPipeline<'a> {
    pub(super) fn new(key: &'a str) -> Self {
        Self {
            key,
            native: OnceCell::new(),
        }
    }

    pub(super) fn native(
        &self,
        ctx: &ContextState<'_>,
        cancel: &CancellationToken,
    ) -> Result<&PreparedProjection> {
        self.native
            .get_or_init(|| {
                (|| -> Result<_> {
                    PreparedProjection::new(
                        ctx.inputs.snapshot()?,
                        self.key,
                        &ctx.build_options(),
                        &ctx.homes.build_context(),
                        false,
                        !ctx.fresh,
                        cancel,
                    )
                })()
                .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .map_err(|error| eyre::eyre!("{error}"))
    }
}
