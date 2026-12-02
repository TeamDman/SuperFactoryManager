use std::path::PathBuf;

#[derive(Debug)]
pub(in crate::jar_build::engine::engine_run) struct MinecraftAssets {
    pub(in crate::jar_build::engine::engine_run) root: PathBuf,
    pub(in crate::jar_build::engine::engine_run) index_id: String,
}
