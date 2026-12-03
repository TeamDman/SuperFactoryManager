use facet::Facet;
use sfm_build::jar_build::json_path::JsonPath;
use std::path::PathBuf;

/// A plan locates its cache; only the snapshot receipt proves compile success.
#[derive(Facet)]
pub(super) struct HotswapCachePlan {
    #[facet(proxy = JsonPath)]
    pub cache_dir: PathBuf,
}
