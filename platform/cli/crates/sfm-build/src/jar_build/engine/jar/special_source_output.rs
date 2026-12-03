use crate::jar_build::engine::engine_execute::PendingDependencyJar;
use std::path::Path;

#[derive(Clone, Copy)]
pub(in crate::jar_build::engine) enum SpecialSourceOutput<'a> {
    Direct(&'a Path),
    Pending(&'a PendingDependencyJar<'a>),
}
