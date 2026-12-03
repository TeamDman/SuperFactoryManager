use facet::Facet;
use figue as args;
use sfm_build::curseforge::CurseforgeApiSecret;
use sfm_build::curseforge::CurseforgeDiscovery;
use sfm_build::curseforge::CurseforgeHttpClient;
use sfm_build::curseforge::CurseforgeModLoader;
use sfm_build::curseforge::CurseforgeProjectFileItem;
use sfm_build::curseforge::CurseforgeProjectId;
use sfm_build::curseforge::file_supported_loaders;
use sfm_build::curseforge::list_project_files_for_version;
use sfm_core::terminal_output::stdout_line;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// List `CurseForge` files for one selected project without changing an SFM lockfile.
#[derive(Facet)]
pub struct CurseforgeModFilesArgs {
    /// Exact `CurseForge` project ID chosen from `curseforge mod search`.
    #[facet(args::positional)]
    pub project: u64,
    /// Exact Minecraft version to match.
    #[facet(args::named)]
    pub minecraft: String,
    /// Mod loader to match.
    #[facet(args::named)]
    pub loader: CurseforgeModLoader,
    /// Explicit Core API key; otherwise use its environment variable or a discovery lease.
    #[facet(default, sensitive, args::named)]
    pub api_key: Option<String>,
    /// Removed author-token fallback; use explicit discovery login instead.
    #[facet(default, sensitive, args::named)]
    pub token: Option<String>,
    /// Removed implicit lookup; pass this option to auth login instead.
    #[facet(default, args::named)]
    pub op_secret: Option<String>,
}

impl CurseforgeModFilesArgs {
    /// # Errors
    ///
    /// Returns an error when credentials cannot be resolved or the Core API query fails.
    pub fn invoke(self, discovery: &CurseforgeDiscovery) -> eyre::Result<()> {
        let (key, _credential_source) =
            CurseforgeApiSecret::resolve_core(discovery, self.api_key, self.token, self.op_secret)?;
        let client = CurseforgeHttpClient::new_core_api(key)?;
        let files = list_project_files_for_version(
            &client,
            CurseforgeProjectId(self.project),
            &self.minecraft,
            self.loader,
        )?;
        print_files(&files)
    }
}

fn print_files(files: &[CurseforgeProjectFileItem]) -> eyre::Result<()> {
    stdout_line("id\tfile-name\tdisplay-name\trelease-type\tpublished\tversions\tloaders")?;
    for file in files {
        let loaders = file_supported_loaders(file)
            .into_iter()
            .map(CurseforgeModLoader::label)
            .collect::<Vec<_>>();
        stdout_line(format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            file.id,
            file.file_name.as_deref().unwrap_or("-"),
            file.display_name.as_deref().unwrap_or("-"),
            release_type_label(file.release_type),
            file.file_date.as_deref().unwrap_or("-"),
            file.game_versions.join(","),
            if loaders.is_empty() {
                "-".to_owned()
            } else {
                loaders.join(",")
            }
        ))?;
    }
    Ok(())
}

fn release_type_label(release_type: Option<u32>) -> &'static str {
    match release_type {
        Some(1) => "release",
        Some(2) => "beta",
        Some(3) => "alpha",
        _ => "unknown",
    }
}

impl Debug for CurseforgeModFilesArgs {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("CurseforgeModFilesArgs")
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_type_labels_are_not_recommendations() {
        assert_eq!(release_type_label(Some(1)), "release");
        assert_eq!(release_type_label(Some(2)), "beta");
        assert_eq!(release_type_label(Some(3)), "alpha");
        assert_eq!(release_type_label(None), "unknown");
    }
}
