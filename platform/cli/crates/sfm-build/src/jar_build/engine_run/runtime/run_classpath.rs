use super::super::build_execution::forge_build_holds::DependencyRemapHold;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct RunClasspath {
    pub(super) legacy: Vec<PathBuf>,
    pub(super) userdev_mods: Vec<PathBuf>,
    // A run is a new command after the build. Keep remap readers through
    // session capture; the JVM then reads only private launch-input copies.
    pub(super) held_dependency_remaps: Vec<DependencyRemapHold>,
}
