//! Mutable invocation-owned state retained through one runtime launch.

use crate::artifact_lock::ArtifactLock;
use crate::jar_build::engine::engine_run::ForgeBuildHolds;
use std::path::PathBuf;

pub(in crate::jar_build::engine) struct RunLaunchState<'a> {
    pub(in crate::jar_build::engine) build_cache_lock: &'a mut Option<ArtifactLock>,
    pub(in crate::jar_build::engine) owned_console_log: &'a mut Option<PathBuf>,
    pub(in crate::jar_build::engine) build_holds: Option<&'a mut ForgeBuildHolds>,
}
