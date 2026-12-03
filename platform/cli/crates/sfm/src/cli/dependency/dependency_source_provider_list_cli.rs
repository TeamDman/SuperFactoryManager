use super::DependencySourceSelectionArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;

#[derive(Facet, Debug)]
pub struct DependencySourceProviderListArgs {
    /// Optional dependency or dependency/component filter.
    #[facet(default, args::positional)]
    pub target: Option<String>,
    #[facet(default, flatten)]
    pub selection: DependencySourceSelectionArgs,
}

impl DependencySourceProviderListArgs {
    pub(super) fn invoke(
        self,
        cancellation_token: &CancellationToken,
        workspace: &DependencySourceWorkspace<'_>,
        cache_home: &CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        cancellation_token.bail_if_cancelled()?;
        let inventory = workspace.load_inventory(cache_home, app_home)?;
        let mut rows = 0;
        for dependency in inventory.dependencies() {
            for component in &dependency.components {
                let identity = format!("{}/{}", dependency.id, component.id);
                if self
                    .target
                    .as_ref()
                    .is_some_and(|target| target != &dependency.id && target != &identity)
                {
                    continue;
                }
                for provider in inventory.source_providers(component) {
                    rows += 1;
                    let status = provider.status()?;
                    stdout_line(format!(
                        "{} | {} | {} | priority={} | any={} | locked=yes | status={} | roots={} | unavailable={}",
                        identity,
                        provider.id(),
                        provider.kind().label(),
                        provider.priority(),
                        if provider.priority() == 0 {
                            "selected"
                        } else {
                            "fallback"
                        },
                        status.label(),
                        provider
                            .searchable_roots()?
                            .iter()
                            .map(|root| root.display().to_string())
                            .collect::<Vec<_>>()
                            .join(","),
                        provider.unavailable_reason()?.unwrap_or("-")
                    ))?;
                }
            }
        }
        if rows == 0 {
            stdout_line("No configured source providers matched.")?;
        }
        Ok(())
    }
}
