use crate::discovery::instance_descriptor_dir;
use std::path::PathBuf;

pub(in crate::cli) fn descriptor_directory(path: Option<PathBuf>) -> eyre::Result<PathBuf> {
    path.map_or_else(instance_descriptor_dir, Ok)
}
