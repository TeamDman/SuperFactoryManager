use super::InvocationContext;
use super::SourceCatalogQuery;
use super::SourceCatalogRequest;
use super::source_catalog_target::SourceCatalogTarget;
use crate::cancellation::CancellationToken;
use std::io::Write;
use std::path::PathBuf;

#[derive(Debug)]
pub struct SourceCatalogCommand {
    target: SourceCatalogTarget,
    query: SourceCatalogQuery,
    cancellation_token: CancellationToken,
}

impl SourceCatalogCommand {
    #[must_use]
    pub fn new(
        request: SourceCatalogRequest,
        invocation: InvocationContext,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            target: SourceCatalogTarget::Selected {
                targets: Box::new(request.targets),
                invocation,
            },
            query: request.query,
            cancellation_token,
        }
    }

    #[must_use]
    pub fn new_project(
        project_root: PathBuf,
        query: SourceCatalogQuery,
        cancellation_token: CancellationToken,
    ) -> Self {
        Self {
            target: SourceCatalogTarget::GeneratedProject(project_root),
            query,
            cancellation_token,
        }
    }

    /// # Errors
    ///
    /// Returns an error if the selected sources cannot be catalogued or the result cannot be written.
    pub fn invoke(self, output: &mut (impl Write + Send)) -> eyre::Result<()> {
        match self.target {
            SourceCatalogTarget::Selected {
                targets,
                invocation,
            } => super::engine::invoke_source_catalog(
                &targets,
                &invocation,
                &self.query,
                &self.cancellation_token,
                output,
            ),
            SourceCatalogTarget::GeneratedProject(project_root) => {
                super::engine::invoke_project_source_catalog(
                    &project_root,
                    &self.query,
                    &self.cancellation_token,
                    output,
                )
            }
        }
    }
}
