use crate::branch_targets::BranchQuery;
use crate::branch_targets::MinecraftVersion;
use crate::paths::AppHome;
use eyre::Context;
use std::collections::BTreeSet;
use std::fs::read_to_string;
use std::path::PathBuf;

const CURSEFORGE_POPULAR_BRANCHES_FILE: &str = "curseforge_popular_minecraft_versions.txt";

pub(crate) fn resolve_cached_popular_branch_query(app_home: &AppHome) -> eyre::Result<BranchQuery> {
    let versions = read_popular_minecraft_versions(app_home)?;
    if versions.is_empty() {
        eyre::bail!(
            "No popular Minecraft versions cached. Use `sfm curseforge popular add <version>` or `sfm curseforge popular sync` first."
        );
    }
    let predicates = versions.iter().map(ToString::to_string).collect::<Vec<_>>();
    BranchQuery::parse(&predicates.join(" OR "))
}

/// # Errors
/// Returns an error if the popularity cache cannot be read or contains an invalid version.
pub fn read_popular_minecraft_versions(
    app_home: &AppHome,
) -> eyre::Result<BTreeSet<MinecraftVersion>> {
    let path = popular_versions_path(app_home);
    if !path.is_file() {
        return Ok(BTreeSet::new());
    }
    let content = read_to_string(&path)
        .wrap_err_with(|| format!("Failed to read popular cache: {}", path.display()))?;
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(MinecraftVersion::parse)
        .collect()
}

#[must_use]
pub fn popular_versions_path(app_home: &AppHome) -> PathBuf {
    app_home.file_path(CURSEFORGE_POPULAR_BRANCHES_FILE)
}
