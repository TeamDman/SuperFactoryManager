use crate::cli::Cli;
use crate::cli::Command as CliCommand;
use crate::cli::dependency::DependencyArgs;
use crate::cli::dependency::DependencyCommand;
use crate::cli::dependency::DependencySourceAcquireArgs;
use crate::cli::dependency::DependencySourceArgs;
use crate::cli::dependency::DependencySourceCommand;
use crate::cli::dependency::DependencySourceSelection;
use crate::cli::global_args::GlobalArgs;
use figue::ToArgs;
use sfm_build::dependency_sources::SourceProviderFilter;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SourceAcquisitionScope {
    Target(String),
    All,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SourceAcquisitionRecommendation {
    pub(crate) scope: SourceAcquisitionScope,
    pub(crate) filter: SourceProviderFilter,
    pub(crate) selection: DependencySourceSelection,
    cache_root: Option<PathBuf>,
}

impl SourceAcquisitionRecommendation {
    #[must_use]
    pub(crate) fn target(
        target: impl Into<String>,
        selection: impl Into<DependencySourceSelection>,
        filter: SourceProviderFilter,
    ) -> Self {
        Self {
            scope: SourceAcquisitionScope::Target(target.into()),
            filter,
            selection: selection.into(),
            cache_root: None,
        }
    }

    #[must_use]
    pub(crate) const fn all(
        selection: DependencySourceSelection,
        filter: SourceProviderFilter,
    ) -> Self {
        Self {
            scope: SourceAcquisitionScope::All,
            filter,
            selection,
            cache_root: None,
        }
    }

    #[must_use]
    pub(crate) fn with_cache_root(mut self, cache_root: Option<&Path>) -> Self {
        self.cache_root = cache_root.map(Path::to_path_buf);
        self
    }

    #[must_use]
    pub(crate) fn to_cli(&self) -> Cli {
        let (provider, provider_id) = self.filter.acquire_arguments();
        let (target, all) = match &self.scope {
            SourceAcquisitionScope::Target(target) => (Some(target.clone()), false),
            SourceAcquisitionScope::All => (None, true),
        };
        Cli {
            global_args: GlobalArgs::default(),
            command: CliCommand::Dependency(DependencyArgs {
                command: DependencyCommand::Source(DependencySourceArgs {
                    cache_root: self.cache_root.clone(),
                    command: DependencySourceCommand::Acquire(DependencySourceAcquireArgs {
                        target,
                        all,
                        provider,
                        provider_id,
                        parallel: None,
                        selection: self.selection.to_args(),
                        java_home: None,
                    }),
                }),
            }),
            builtins: figue::FigueBuiltins::default(),
        }
    }

    pub(crate) fn render(&self) -> eyre::Result<String> {
        self.to_cli()
            .to_args_string_with_current_exe()
            .map(|command| command.to_string_lossy().into_owned())
            .map_err(eyre::Report::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sfm_build::branch_selector::BranchSelector;
    use sfm_build::dependency_sources::DependencySourceProviderSelector;
    #[test]
    fn typed_target_and_all_recommendations_roundtrip_through_figue() {
        let recommendations = [
            SourceAcquisitionRecommendation::target(
                "cc-tweaked/main",
                BranchSelector("1.19.2".to_owned()),
                SourceProviderFilter::default(),
            ),
            SourceAcquisitionRecommendation::all(
                BranchSelector("1.19.2".to_owned()).into(),
                SourceProviderFilter {
                    provider: None,
                    provider_id: Some("upstream".to_owned()),
                },
            ),
            SourceAcquisitionRecommendation::all(
                BranchSelector("1.19.2".to_owned()).into(),
                SourceProviderFilter {
                    provider: Some(DependencySourceProviderSelector::Git),
                    provider_id: None,
                },
            ),
        ];

        for (index, recommendation) in recommendations.into_iter().enumerate() {
            let rendered = recommendation.render().expect("recommendation display");
            assert!(rendered.contains("dependency source acquire"));
            let arguments = recommendation
                .to_cli()
                .to_args()
                .expect("typed recommendation should render")
                .iter()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            let argument_refs = arguments.iter().map(String::as_str).collect::<Vec<_>>();
            let parsed = figue::from_slice::<Cli>(&argument_refs)
                .into_result()
                .expect("typed recommendation should parse")
                .get_silent();
            let CliCommand::Dependency(DependencyArgs {
                command:
                    DependencyCommand::Source(DependencySourceArgs {
                        command: DependencySourceCommand::Acquire(acquire),
                        ..
                    }),
            }) = parsed.command
            else {
                panic!("expected dependency source acquire command");
            };
            assert_eq!(acquire.selection, recommendation.selection.to_args());
            assert_ne!(acquire.provider.is_some(), acquire.provider_id.is_some());
            match index {
                0 => {
                    assert_eq!(acquire.target.as_deref(), Some("cc-tweaked/main"));
                    assert!(!acquire.all);
                    assert_eq!(
                        acquire.provider,
                        Some(DependencySourceProviderSelector::Any)
                    );
                }
                1 => {
                    assert_eq!(acquire.target, None);
                    assert!(acquire.all);
                    assert_eq!(acquire.provider_id.as_deref(), Some("upstream"));
                }
                2 => {
                    assert_eq!(acquire.target, None);
                    assert!(acquire.all);
                    assert_eq!(
                        acquire.provider,
                        Some(DependencySourceProviderSelector::Git)
                    );
                }
                _ => unreachable!(),
            }
        }
    }
}
