//! Time and diagnostic coordination selected for one native launch.

use std::path::Path;
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub(in crate::jar_build::engine) struct RunLaunchPolicy<'a> {
    pub(in crate::jar_build::engine) timeout: Option<Duration>,
    pub(in crate::jar_build::engine) diagnostic_launch_gate: Option<&'a Path>,
}
