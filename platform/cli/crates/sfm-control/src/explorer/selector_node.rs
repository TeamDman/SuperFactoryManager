use super::component_encoding::encode_component;

/// One pure set-valued selector AST node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SelectorNode {
    /// Exact stable identity.
    Id(String),
    /// Human-assigned selection name.
    Name(String),
    /// Explicitly focused entity in a focus-capable domain.
    Focused,
    /// Every entity in the domain snapshot.
    All,
    /// Set union.
    Union(Vec<Self>),
    /// Set intersection.
    Intersection(Vec<Self>),
    /// Include minus one or more exclusions.
    Difference {
        /// Included selector.
        include: Box<Self>,
        /// Excluded selectors.
        exclude: Vec<Self>,
    },
}

impl SelectorNode {
    pub(super) fn canonical(&self) -> String {
        match self {
            Self::Id(value) => format!("id({})", encode_component(value)),
            Self::Name(value) => format!("name({})", encode_component(value)),
            Self::Focused => "focused".to_owned(),
            Self::All => "all".to_owned(),
            Self::Union(selectors) => canonical_selector_call("union", selectors),
            Self::Intersection(selectors) => canonical_selector_call("intersection", selectors),
            Self::Difference { include, exclude } => format!(
                "difference({},{})",
                include.canonical(),
                exclude
                    .iter()
                    .map(Self::canonical)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

fn canonical_selector_call(name: &str, selectors: &[SelectorNode]) -> String {
    format!(
        "{name}({})",
        selectors
            .iter()
            .map(SelectorNode::canonical)
            .collect::<Vec<_>>()
            .join(",")
    )
}
