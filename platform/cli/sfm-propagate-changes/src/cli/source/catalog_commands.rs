//! Public source commands use the projection catalog.

use super::catalog_release_args::CatalogReleaseArgs;
use super::comparison_cli::SourceComparisonArgs;
use super::core_project_cli::CoreProjectArgs;
use super::oracle_cli::SourceOracleArgs;
use super::projection::SourceProjectionArgs;
use super::projection_catalog_cli::SourceListArgs;
use super::projection_catalog_cli::SourceRenderArgs;
use super::projection_catalog_cli::SourceShowArgs;
use super::release_report_cli::ReleaseReportArgs;
use super::simplify_cli::SimplifyArgs;
use super::source_cli::LegacySourceArgs;
use super::source_trace_cli::SourceTraceArgs;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
#[cfg(test)]
use crate::paths::AppHome;
#[cfg(test)]
use crate::paths::CacheHome;
use eyre::Result;
use facet::Facet;
use figue::{self as args};
use std::path::Path;

#[derive(Debug, Facet)]
pub struct SourceArgs {
    #[facet(args::subcommand)]
    pub command: SourceCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SourceCommand {
    /// Prepare comparison roots and representation children for the in-game Explorer.
    InspectPrepare(super::inspection_cli::InspectionArgs),
    /// Prepare class evidence for the JAR pairs in a release-report manifest.
    InspectReportClasses(super::inspection_cli::InspectionReportClassesArgs),
    /// Compare two release projections and their built JARs in Explorer.
    InspectRelease(super::inspection_cli::InspectionReleaseArgs),
    /// Exercise the native inspection pipeline and headless Java probes.
    InspectQualify(super::inspection_cli::InspectionQualifyArgs),
    /// Run focused JUnit workspace tests against a native Java build.
    InspectWorkspaceTests(super::inspection_cli::InspectionWorkspaceTestsArgs),
    /// Prepare reusable comparison evidence, captured sides and the HTML viewer.
    ComparePrepare(SourceComparisonArgs),
    /// Query declared issue relevance for one file in an explicitly selected input.
    References(super::references_cli::SourceReferencesArgs),
    /// Inspect exact catalog-selected release metadata without publishing.
    Release(CatalogReleaseArgs),
    /// Assemble a local HTML release report from explicit evidence.
    ReleaseReport(ReleaseReportArgs),
    /// Compare pinned Git oracles with current core-rendered projections.
    Oracle(SourceOracleArgs),
    /// Generate, check and build projects from the core template tree.
    Project(CoreProjectArgs),
    /// Work with named projections generated from the core template tree.
    Projection(SourceProjectionArgs),
    /// List named projections and their explicit feature selections.
    List(SourceListArgs),
    /// Inspect one named projection.
    Show(SourceShowArgs),
    /// Render one core-owned source file.
    Render(SourceRenderArgs),
    /// Inspect one generated file's ownership and edit state.
    Trace(SourceTraceArgs),
    /// Find whitespace-only candidate regions in manifested Java; never rewrite.
    Simplify(SimplifyArgs),
    /// Historical snapshot/preset operations for pre-consolidation checkouts.
    Legacy(LegacySourceArgs),
}

impl SourceArgs {
    /// Dispatch current catalog commands or explicitly requested legacy tooling.
    ///
    /// # Errors
    /// Returns invalid-input, contributor-conflict and command execution errors.
    pub fn invoke_in(
        self,
        cancellation: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> Result<CliOutput> {
        match self.command {
            SourceCommand::InspectPrepare(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::InspectReportClasses(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::InspectRelease(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::InspectQualify(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::InspectWorkspaceTests(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::ComparePrepare(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::References(args) => args.invoke(cancellation),
            SourceCommand::ReleaseReport(args) => args.invoke(cancellation),
            SourceCommand::Release(args) => args.invoke_in(cancellation, invocation_dir),
            SourceCommand::Oracle(args) => args.invoke_in(cancellation, invocation_dir, homes),
            SourceCommand::Project(args) => args.invoke_in(cancellation, invocation_dir, homes),
            SourceCommand::Projection(args) => args.invoke_in(invocation_dir, cancellation),
            SourceCommand::List(args) => args.invoke_in(invocation_dir),
            SourceCommand::Show(args) => args.invoke_in(invocation_dir),
            SourceCommand::Render(args) => args.invoke_in(invocation_dir),
            SourceCommand::Trace(args) => args.invoke_in(),
            SourceCommand::Simplify(args) => args.invoke_in(cancellation, invocation_dir),
            SourceCommand::Legacy(args) => args.invoke_in(cancellation, invocation_dir, homes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_import_cannot_recreate_snapshots_in_catalog_repository() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("platform/minecraft")).unwrap();
        std::fs::write(
            temp.path().join("platform/minecraft/projections.json"),
            b"{}",
        )
        .unwrap();
        let args = LegacySourceArgs {
            command: super::super::source_cli::LegacySourceCommand::ImportRelease(
                super::super::source_cli::SourceImportReleaseArgs {
                    repo_root: temp.path().to_path_buf(),
                },
            ),
        };
        let error = args
            .invoke_in(
                &CancellationToken::new(),
                temp.path(),
                &InvocationHomes::new(
                    AppHome(temp.path().join("settings")),
                    Ok(CacheHome(temp.path().join("cache"))),
                ),
            )
            .unwrap_err();
        assert!(error.to_string().contains("use source project"));
        assert!(
            !temp
                .path()
                .join("platform/minecraft/release-baselines")
                .exists()
        );
    }
}
