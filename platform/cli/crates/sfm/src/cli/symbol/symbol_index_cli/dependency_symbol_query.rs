use sfm_java_analysis::java_analysis::JavaSymbolGlob;
use sfm_java_analysis::java_analysis::JavaSymbolIndex;
use sfm_java_analysis::java_analysis::JavaSymbolKind;
use sfm_java_analysis::java_analysis::JavaSymbolSelector;
use sfm_java_analysis::java_analysis::JavaSymbolSelectorKind;

#[derive(Clone, Copy)]
pub(in crate::cli::symbol) enum DependencySymbolQuery<'a> {
    Definition(&'a JavaSymbolSelector),
    Usages(&'a JavaSymbolSelector),
    List(&'a JavaSymbolGlob),
}

impl DependencySymbolQuery<'_> {
    pub(super) fn exact_generated_selector(self) -> Option<JavaSymbolSelector> {
        match self {
            Self::Definition(selector) | Self::Usages(selector) => {
                let owner = selector.owner();
                (owner.contains('.') && !owner.contains(['*', '?', ' '])).then(|| selector.clone())
            }
            Self::List(pattern) => {
                let owner = pattern.pattern();
                (owner.contains('.') && !owner.contains(['*', '?', ' '])).then(|| {
                    JavaSymbolSelector::Type {
                        owner: owner.to_owned(),
                    }
                })
            }
        }
    }

    pub(super) fn has_local_match(self, index: &JavaSymbolIndex) -> bool {
        match self {
            Self::Definition(selector) | Self::Usages(selector) => {
                !index.definition(selector).definitions.is_empty()
            }
            Self::List(pattern) => !index.list(pattern).definitions.is_empty(),
        }
    }

    pub(super) fn requires_live_members(self) -> bool {
        match self {
            Self::Definition(selector) => selector.to_output().kind != JavaSymbolSelectorKind::Type,
            Self::Usages(_) | Self::List(_) => true,
        }
    }

    pub(super) fn matches_definition(
        self,
        kind: JavaSymbolKind,
        owner: &str,
        name: &str,
        descriptor: Option<&str>,
        qualified_name: &str,
    ) -> bool {
        match self {
            Self::Definition(selector) | Self::Usages(selector) => {
                selector.matches_parts(kind, owner, name, descriptor, qualified_name)
            }
            Self::List(pattern) => {
                pattern.matches_parts(kind, owner, name, descriptor, qualified_name)
            }
        }
    }

    pub(super) fn matches_usage(
        self,
        kind: JavaSymbolKind,
        owner: &str,
        name: &str,
        descriptor: Option<&str>,
        qualified_name: &str,
    ) -> bool {
        match self {
            Self::Usages(selector) => {
                selector.matches_parts(kind, owner, name, descriptor, qualified_name)
            }
            Self::Definition(_) | Self::List(_) => false,
        }
    }
}
