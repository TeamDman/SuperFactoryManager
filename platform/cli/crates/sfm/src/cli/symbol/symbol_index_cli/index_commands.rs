use super::super::SymbolArgs;
use super::super::SymbolCommand;
use super::SymbolIndexArgs;
use super::SymbolIndexCommand;
use super::SymbolIndexRefreshArgs;
use crate::cli::Cli;
use crate::cli::Command as CliCommand;
use crate::cli::dependency::DependencyArgs;
use crate::cli::dependency::DependencyCommand;
use crate::cli::dependency::DependencySourceAcquireArgs;
use crate::cli::dependency::DependencySourceArgs;
use crate::cli::dependency::DependencySourceCommand;
use crate::cli::dependency::DependencySourceSelectionArgs;
use crate::cli::dependency_source_recommendation::SourceAcquisitionRecommendation;
use crate::cli::global_args::GlobalArgs;
use figue::ToArgs;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_classfile_stubs::is_minecraft_classfile_stub_target;
use sfm_build::dependency_sources::SourcePreflight;
use sfm_build::dependency_sources::SourceProviderFilter;
use std::collections::BTreeSet;
use std::path::Path;

pub(super) fn acquisition_commands(
    preflight: &SourcePreflight,
    branch: &BranchSelector,
    project_root: Option<&Path>,
    cache_root: Option<&Path>,
) -> eyre::Result<Vec<String>> {
    let commands = preflight
        .missing
        .iter()
        .filter(|missing| {
            missing.acquirable && !is_minecraft_classfile_stub_target(&missing.target)
        })
        .map(|missing| {
            if project_root.is_some() || cache_root.is_some() {
                let arguments = Cli {
                    global_args: GlobalArgs::default(),
                    command: CliCommand::Dependency(DependencyArgs {
                        command: DependencyCommand::Source(DependencySourceArgs {
                            cache_root: cache_root.map(Path::to_path_buf),
                            command: DependencySourceCommand::Acquire(
                                DependencySourceAcquireArgs {
                                    target: Some(missing.target.clone()),
                                    all: false,
                                    provider: None,
                                    provider_id: None,
                                    parallel: None,
                                    selection: DependencySourceSelectionArgs {
                                        branch: project_root.is_none().then(|| branch.clone()),
                                        project_root: project_root.map(Path::to_path_buf),
                                        ..DependencySourceSelectionArgs::default()
                                    },
                                    java_home: None,
                                },
                            ),
                        }),
                    }),
                    builtins: figue::FigueBuiltins::default(),
                }
                .to_args_string()
                .map_err(eyre::Report::from)?;
                Ok(format!("sfm.exe {}", arguments.to_string_lossy()))
            } else {
                SourceAcquisitionRecommendation::target(
                    missing.target.clone(),
                    branch.clone(),
                    SourceProviderFilter::default(),
                )
                .render()
            }
        })
        .collect::<eyre::Result<BTreeSet<_>>>()?
        .into_iter()
        .collect::<Vec<_>>();
    Ok(commands)
}

pub(super) fn render_refresh_command(
    branch: &BranchSelector,
    project_root: Option<&Path>,
    cache_root: Option<&Path>,
) -> eyre::Result<String> {
    let arguments = Cli {
        global_args: GlobalArgs::default(),
        command: CliCommand::Symbol(SymbolArgs {
            command: SymbolCommand::Index(SymbolIndexArgs {
                cache_root: cache_root.map(Path::to_path_buf),
                command: SymbolIndexCommand::Refresh(SymbolIndexRefreshArgs {
                    branch: project_root.is_none().then(|| branch.clone()),
                    project_root: project_root.map(Path::to_path_buf),
                    projection: None,
                    repo_root: None,
                    java_home: None,
                    rebuild: false,
                }),
            }),
        }),
        builtins: figue::FigueBuiltins::default(),
    }
    .to_args_string()
    .map_err(eyre::Report::from)?;
    Ok(format!("sfm.exe {}", arguments.to_string_lossy()))
}
