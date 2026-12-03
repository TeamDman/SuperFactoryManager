use super::SymbolQueryWorkspaceArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_java_analysis::java_analysis::DefinitionAtPositionEngine;
use sfm_java_analysis::java_analysis::DefinitionAtPositionEngineLimits;
use sfm_java_analysis::java_analysis::SymbolServerIdentity;
use sfm_java_analysis::java_analysis::SymbolServerLimits;
use sfm_java_analysis::java_analysis::SymbolServerState;
use sfm_java_analysis::java_analysis::SymbolServerWorkspaceOutput;
use sfm_java_analysis::java_analysis::run_symbol_server_runtime;
use std::io::Read;
use std::io::Result as IoResult;
use std::io::stdin;
use std::io::stdout as io_stdout;
use std::path::Path;
use std::sync::Arc;

#[derive(Facet, Debug)]
pub struct SymbolServeArgs {
    #[facet(flatten)]
    pub workspace: SymbolQueryWorkspaceArgs,
}

impl SymbolServeArgs {
    /// Resolve one authoritative workspace and serve framed definition and
    /// usage-at-position requests until the client disconnects, shuts down, or
    /// the host is cancelled.
    ///
    /// # Errors
    ///
    /// Returns an error for workspace/dependency setup, invalid worker
    /// configuration, protocol I/O, or cache-generation failure.
    pub fn invoke_in(
        self,
        host: &MinecraftToolchainEnvironment,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: Option<&CacheHome>,
    ) -> eyre::Result<CliOutput> {
        let resolved = self
            .workspace
            .resolve(host, invocation_dir, app_home, cache_home)?;
        let (dependencies, dependency_index, dependency_source_roots) =
            super::load_definition_at_position_dependencies(
                host,
                &resolved,
                cancellation_token,
                app_home,
            )?;
        let served_workspace = SymbolServerWorkspaceOutput::from_workspace_with_dependency_sources(
            &resolved.workspace,
            dependency_index
                .as_ref()
                .map(|index| index.expected_identity.clone()),
            0,
            &dependency_source_roots,
        )?;
        let engine = Arc::new(
            DefinitionAtPositionEngine::new_with_dependency_source_roots(
                resolved.workspace,
                dependencies,
                dependency_index,
                dependency_source_roots,
                DefinitionAtPositionEngineLimits::default(),
            )?,
        );
        let limits = SymbolServerLimits::default();
        let mut state = SymbolServerState::new(
            SymbolServerIdentity {
                server_name: "sfm-propagate-changes".to_owned(),
                server_version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            served_workspace,
            limits,
            cancellation_token.clone(),
        )?;

        tracing::info!(
            target: "sfm::symbol_server",
            source_roots = state.served_workspace().request_workspace.source_roots.len(),
            request_root_mappings = state.served_workspace().roots.len(),
            managed_source_roots = state.served_workspace().managed_source_roots.len(),
            maximum_frame_bytes = limits.max_frame_bytes,
            maximum_pending_definitions = limits.max_pending_definitions,
            "symbol server ready for handshake"
        );
        let stdout = io_stdout();
        let mut writer = stdout.lock();
        let summary = run_symbol_server_runtime(
            SymbolServerStdin,
            &mut writer,
            &mut state,
            &engine,
            cancellation_token,
            limits.max_frame_bytes,
        )?;
        tracing::info!(
            target: "sfm::symbol_server",
            completed_requests = summary.completed_requests,
            failed_requests = summary.failed_requests,
            final_cache_entries = summary.final_cache_entries,
            final_cache_bytes = summary.final_cache_bytes,
            "symbol server stopped"
        );
        Ok(CliOutput::none())
    }
}

struct SymbolServerStdin;

impl Read for SymbolServerStdin {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        stdin().lock().read(buf)
    }
}
