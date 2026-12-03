use super::ExplorerParseError;
use super::SelectorDomain;
use super::component_encoding::decode_component;
use super::function_call::FunctionCall;
use super::selector_node::SelectorNode;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;

/// A selector paired with the only entity domain in which it may resolve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntitySelector {
    /// Typed entity domain.
    domain: SelectorDomain,
    /// Pure set expression.
    node: SelectorNode,
}

impl EntitySelector {
    /// Parse a selector in one explicit entity domain.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for malformed set syntax or a node unsupported
    /// by the selected domain.
    pub fn parse(domain: SelectorDomain, text: &str) -> Result<Self, ExplorerParseError> {
        let node = parse_selector_node(text)?;
        Self::new(domain, node)
    }

    /// Construct one exact identity selector.
    ///
    /// # Errors
    ///
    /// Returns a typed failure if the identity is empty or contains NUL.
    pub fn exact(
        domain: SelectorDomain,
        id: impl Into<String>,
    ) -> Result<Self, ExplorerParseError> {
        let id = id.into();
        validate_selector_value(&id, "selector.empty-id")?;
        Self::new(domain, SelectorNode::Id(id))
    }

    /// Construct one human-named selection selector.
    ///
    /// # Errors
    ///
    /// Returns a typed failure outside the selection domain or for an invalid
    /// name.
    pub fn named(
        domain: SelectorDomain,
        name: impl Into<String>,
    ) -> Result<Self, ExplorerParseError> {
        let name = name.into();
        validate_selector_value(&name, "selector.empty-name")?;
        Self::new(domain, SelectorNode::Name(name))
    }

    /// Construct the focused selector in a focus-capable domain.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for domains without focus semantics.
    pub fn focused(domain: SelectorDomain) -> Result<Self, ExplorerParseError> {
        Self::new(domain, SelectorNode::Focused)
    }

    /// Construct the selector matching every entity in one domain.
    #[must_use]
    pub fn all(domain: SelectorDomain) -> Self {
        Self {
            domain,
            node: SelectorNode::All,
        }
    }

    /// Construct a non-empty union of selectors from one domain.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for no operands or mixed domains.
    pub fn union(domain: SelectorDomain, selectors: Vec<Self>) -> Result<Self, ExplorerParseError> {
        Self::set_operation(domain, selectors, true)
    }

    /// Construct a non-empty intersection of selectors from one domain.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for no operands or mixed domains.
    pub fn intersection(
        domain: SelectorDomain,
        selectors: Vec<Self>,
    ) -> Result<Self, ExplorerParseError> {
        Self::set_operation(domain, selectors, false)
    }

    /// Construct an include-minus-exclusions selector.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for no exclusions or mixed domains.
    pub fn difference(include: Self, exclude: Vec<Self>) -> Result<Self, ExplorerParseError> {
        if exclude.is_empty() {
            return Err(ExplorerParseError::new(
                "selector.difference-arity",
                "difference requires at least one exclude selector",
                0,
            ));
        }
        let domain = include.domain;
        if exclude.iter().any(|selector| selector.domain != domain) {
            return Err(ExplorerParseError::new(
                "selector.domain-mismatch",
                "selector set operations cannot combine entity domains",
                0,
            ));
        }
        Self::new(
            domain,
            SelectorNode::Difference {
                include: Box::new(include.node),
                exclude: exclude.into_iter().map(|selector| selector.node).collect(),
            },
        )
    }

    /// Typed entity domain in which this selector may resolve.
    #[must_use]
    pub fn domain(&self) -> SelectorDomain {
        self.domain
    }

    /// Render the unique canonical selector text.
    #[must_use]
    pub fn canonical(&self) -> String {
        self.node.canonical()
    }

    /// Whether this selector asserts exactly one stable id.
    #[must_use]
    pub fn is_exact_identity(&self) -> bool {
        matches!(self.node, SelectorNode::Id(_))
    }

    pub(super) fn validate(&self) -> Result<(), ExplorerParseError> {
        validate_selector_node(&self.node)?;
        validate_selector_domain(self.domain, &self.node)
    }

    fn new(domain: SelectorDomain, node: SelectorNode) -> Result<Self, ExplorerParseError> {
        validate_selector_node(&node)?;
        validate_selector_domain(domain, &node)?;
        Ok(Self { domain, node })
    }

    fn set_operation(
        domain: SelectorDomain,
        selectors: Vec<Self>,
        union: bool,
    ) -> Result<Self, ExplorerParseError> {
        if selectors.is_empty() {
            return Err(ExplorerParseError::new(
                if union {
                    "selector.empty-union"
                } else {
                    "selector.empty-intersection"
                },
                "set operation requires at least one operand",
                0,
            ));
        }
        if selectors.iter().any(|selector| selector.domain != domain) {
            return Err(ExplorerParseError::new(
                "selector.domain-mismatch",
                "selector set operations cannot combine entity domains",
                0,
            ));
        }
        let nodes = selectors
            .into_iter()
            .map(|selector| selector.node)
            .collect();
        Self::new(
            domain,
            if union {
                SelectorNode::Union(nodes)
            } else {
                SelectorNode::Intersection(nodes)
            },
        )
    }
}

impl Display for EntitySelector {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

fn parse_selector_node(text: &str) -> Result<SelectorNode, ExplorerParseError> {
    match text {
        "focused" => Ok(SelectorNode::Focused),
        "all" => Ok(SelectorNode::All),
        _ => {
            let call = FunctionCall::parse(text)?;
            match call.name.as_str() {
                "id" => decode_selector_scalar(&call, "selector.empty-id").map(SelectorNode::Id),
                "name" => {
                    decode_selector_scalar(&call, "selector.empty-name").map(SelectorNode::Name)
                }
                "union" => {
                    parse_selector_operands(&call, "selector.empty-union").map(SelectorNode::Union)
                }
                "intersection" => parse_selector_operands(&call, "selector.empty-intersection")
                    .map(SelectorNode::Intersection),
                "difference" => {
                    if call.arguments.len() < 2 {
                        return Err(ExplorerParseError::new(
                            "selector.difference-arity",
                            "difference requires an include and at least one exclude selector",
                            0,
                        ));
                    }
                    let include = Box::new(parse_selector_node(&call.arguments[0])?);
                    let exclude = call.arguments[1..]
                        .iter()
                        .map(|argument| parse_selector_node(argument))
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok(SelectorNode::Difference { include, exclude })
                }
                _ => Err(ExplorerParseError::new(
                    "selector.unknown-function",
                    format!("unknown selector function: {}", call.name),
                    0,
                )),
            }
        }
    }
}

fn validate_selector_node(node: &SelectorNode) -> Result<(), ExplorerParseError> {
    match node {
        SelectorNode::Id(value) => validate_selector_value(value, "selector.empty-id"),
        SelectorNode::Name(value) => validate_selector_value(value, "selector.empty-name"),
        SelectorNode::Focused | SelectorNode::All => Ok(()),
        SelectorNode::Union(children) | SelectorNode::Intersection(children) => {
            if children.is_empty() {
                return Err(ExplorerParseError::new(
                    "selector.empty-set-operation",
                    "set operation requires at least one operand",
                    0,
                ));
            }
            for child in children {
                validate_selector_node(child)?;
            }
            Ok(())
        }
        SelectorNode::Difference { include, exclude } => {
            if exclude.is_empty() {
                return Err(ExplorerParseError::new(
                    "selector.difference-arity",
                    "difference requires at least one exclude selector",
                    0,
                ));
            }
            validate_selector_node(include)?;
            for child in exclude {
                validate_selector_node(child)?;
            }
            Ok(())
        }
    }
}

fn validate_selector_domain(
    domain: SelectorDomain,
    node: &SelectorNode,
) -> Result<(), ExplorerParseError> {
    match node {
        SelectorNode::Focused if !domain.focus_capable() => Err(ExplorerParseError::new(
            "selector.focus-unsupported",
            format!("focused is not supported for {domain:?}"),
            0,
        )),
        SelectorNode::Name(_) if !domain.name_capable() => Err(ExplorerParseError::new(
            "selector.name-unsupported",
            "name is only supported for selections",
            0,
        )),
        SelectorNode::Union(children) | SelectorNode::Intersection(children) => {
            for child in children {
                validate_selector_domain(domain, child)?;
            }
            Ok(())
        }
        SelectorNode::Difference { include, exclude } => {
            validate_selector_domain(domain, include)?;
            for child in exclude {
                validate_selector_domain(domain, child)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn decode_selector_scalar(
    call: &FunctionCall,
    empty_code: &'static str,
) -> Result<String, ExplorerParseError> {
    call.require_arity(1, "selector.scalar-arity")?;
    let value = &call.arguments[0];
    if value.contains(['(', ')', ',']) {
        return Err(ExplorerParseError::new(
            "selector.invalid-scalar",
            format!("{} requires one scalar value", call.name),
            0,
        ));
    }
    let decoded = decode_component(value, call.name.len() + 1)?;
    validate_selector_value(&decoded, empty_code)?;
    Ok(decoded)
}

fn validate_selector_value(
    value: &str,
    empty_code: &'static str,
) -> Result<(), ExplorerParseError> {
    if value.is_empty() {
        return Err(ExplorerParseError::new(
            empty_code,
            "selector value must not be empty",
            0,
        ));
    }
    if value.contains('\0') {
        return Err(ExplorerParseError::new(
            "selector.invalid-unicode",
            "selector value contains NUL",
            0,
        ));
    }
    Ok(())
}

fn parse_selector_operands(
    call: &FunctionCall,
    empty_code: &'static str,
) -> Result<Vec<SelectorNode>, ExplorerParseError> {
    if call.arguments.is_empty() {
        return Err(ExplorerParseError::new(
            empty_code,
            "set operation requires at least one operand",
            0,
        ));
    }
    call.arguments
        .iter()
        .map(|argument| parse_selector_node(argument))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_domains_and_set_nodes_fail_closed() {
        let selector = EntitySelector::parse(
            SelectorDomain::Explorer,
            "difference(all,union(id(explorer-1),focused))",
        )
        .expect("explorer selector");
        assert_eq!(
            selector.canonical(),
            "difference(all,union(id(explorer-1),focused))"
        );
        EntitySelector::parse(SelectorDomain::Explorer, "name(wrong)").unwrap_err();
        EntitySelector::parse(SelectorDomain::Selection, "focused").unwrap_err();
        EntitySelector::parse(SelectorDomain::Explorer, "union()").unwrap_err();
    }

    #[test]
    fn selector_values_and_case_normalization_match_java() {
        let exact = EntitySelector::exact(SelectorDomain::Explorer, "explorer with spaces")
            .expect("exact selector");
        assert_eq!(exact.canonical(), "id(explorer%20with%20spaces)");
        assert!(exact.is_exact_identity());

        let named = EntitySelector::parse(SelectorDomain::Selection, "name(review%20selection)")
            .expect("named selection");
        assert_eq!(named.canonical(), "name(review%20selection)");

        let case_normalized =
            EntitySelector::parse(SelectorDomain::Explorer, "UNION(id(explorer-1),all)")
                .expect("Java parser normalizes function names");
        assert_eq!(case_normalized.canonical(), "union(id(explorer-1),all)");
    }
}
