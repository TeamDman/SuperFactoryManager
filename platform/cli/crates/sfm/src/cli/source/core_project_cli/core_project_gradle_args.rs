use super::CoreProjectSelectionArgs;
use facet::Facet;
use figue::{self as args};
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreProjectGradleArgs {
    #[facet(flatten)]
    pub project: CoreProjectSelectionArgs,
    /// Explicit JDK home; otherwise use the projected exact toolchain lock.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
    /// Defaults to jar for build or runClient for run.
    #[facet(default, args::named)]
    pub task: Option<String>,
    /// Optional declared Gradle profile, such as rust-toolchain.
    #[facet(default, args::named)]
    pub gradle_profile: Option<String>,
    /// Use only previously cached Gradle dependencies and Minecraft assets.
    #[facet(default = false, args::named)]
    pub offline: bool,
}
