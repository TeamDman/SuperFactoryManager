//! Public source commands use the projection catalog.

use super::catalog_release_args::CatalogReleaseArgs;
use super::comparison_cli::SourceComparisonArgs;
use super::core_project_cli::CoreProjectArgs;
use super::projection::SourceProjectionArgs;
use super::projection_catalog_cli::SourceListArgs;
use super::projection_catalog_cli::SourceRenderArgs;
use super::projection_catalog_cli::SourceShowArgs;
use super::release_report_cli::ReleaseReportArgs;
use super::simplify_cli::SimplifyArgs;
use super::source_trace_cli::SourceTraceArgs;
use crate::cancellation::CancellationToken;
use crate::cli::InvocationHomes;
use crate::cli::output::CliOutput;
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
    /// Run focused `JUnit` workspace tests against a native Java build.
    InspectWorkspaceTests(super::inspection_cli::InspectionWorkspaceTestsArgs),
    /// Prepare reusable comparison evidence, captured sides and the HTML viewer.
    ComparePrepare(SourceComparisonArgs),
    /// Query declared issue relevance for one file in an explicitly selected input.
    References(super::references_cli::SourceReferencesArgs),
    /// Inspect exact catalog-selected release metadata without publishing.
    Release(CatalogReleaseArgs),
    /// Assemble a local HTML release report from explicit evidence.
    ReleaseReport(ReleaseReportArgs),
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
}

impl SourceArgs {
    /// Dispatch catalog commands.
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
            SourceCommand::InspectQualify(args) => {
                args.invoke(cancellation, invocation_dir, homes.host())
            }
            SourceCommand::InspectWorkspaceTests(args) => {
                args.invoke(cancellation, invocation_dir, homes.host())
            }
            SourceCommand::ComparePrepare(args) => args.invoke(cancellation, invocation_dir),
            SourceCommand::References(args) => args.invoke(cancellation),
            SourceCommand::ReleaseReport(args) => args.invoke(cancellation),
            SourceCommand::Release(args) => args.invoke_in(cancellation, invocation_dir),
            SourceCommand::Project(args) => args.invoke_in(cancellation, invocation_dir, homes),
            SourceCommand::Projection(args) => {
                args.invoke_in(invocation_dir, homes.app_home(), cancellation)
            }
            SourceCommand::List(args) => args.invoke_in(invocation_dir, homes.app_home()),
            SourceCommand::Show(args) => args.invoke_in(invocation_dir, homes.app_home()),
            SourceCommand::Render(args) => args.invoke_in(invocation_dir, homes.app_home()),
            SourceCommand::Trace(args) => args.invoke_in(),
            SourceCommand::Simplify(args) => args.invoke_in(cancellation, invocation_dir),
        }
    }
}
