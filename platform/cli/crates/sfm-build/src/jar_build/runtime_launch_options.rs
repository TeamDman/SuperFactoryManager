use super::JavaMaxHeapMib;
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct RuntimeLaunchOptions {
    pub runtime_slot: Option<u32>,
    pub share_runtime: bool,
    pub java_max_heap_mib: Option<JavaMaxHeapMib>,
    pub diagnostic_launch_gate: Option<PathBuf>,
}
