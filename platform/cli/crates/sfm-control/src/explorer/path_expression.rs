use super::EntitySelector;
use super::ExplorerParseError;
use super::SelectorDomain;
use super::SfmPath;
use super::function_call::FunctionCall;
use super::path_expression_node::PathExpressionNode;
use std::fmt;
use std::fmt::Display;
use std::fmt::Formatter;

/// One expression that resolves to zero or more concrete paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathExpression {
    node: PathExpressionNode,
}

impl PathExpression {
    /// Parse a canonical path expression.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for malformed paths, set functions, arity, or
    /// selection dereferences.
    pub fn parse(text: &str) -> Result<Self, ExplorerParseError> {
        if let Some(offset) = text.find('|') {
            return Err(ExplorerParseError::new(
                "path-expression.pipe-aggregate-forbidden",
                "pipe-concatenated paths are not a path expression",
                offset,
            ));
        }
        let first_parenthesis = text.find('(');
        let scheme = text.find("://");
        if scheme.is_some()
            && first_parenthesis.is_none_or(|parenthesis| scheme.is_some_and(|at| parenthesis > at))
        {
            return SfmPath::parse(text).map(Self::literal);
        }
        let call = FunctionCall::parse(text)?;
        match call.name.as_str() {
            "members" => {
                call.require_arity(1, "path-expression.arity")?;
                let selector =
                    EntitySelector::parse(SelectorDomain::Selection, &call.arguments[0])?;
                Self::members(selector)
            }
            "children" => {
                call.require_arity(1, "path-expression.arity")?;
                Self::parse(&call.arguments[0]).map(Self::children)
            }
            "union" => Self::union(parse_path_operands(&call, "path-expression.empty-union")?),
            "intersection" => Self::intersection(parse_path_operands(
                &call,
                "path-expression.empty-intersection",
            )?),
            "difference" => {
                if call.arguments.len() < 2 {
                    return Err(ExplorerParseError::new(
                        "path-expression.difference-arity",
                        "difference requires an include and at least one exclude expression",
                        0,
                    ));
                }
                let include = Self::parse(&call.arguments[0])?;
                let exclude = call.arguments[1..]
                    .iter()
                    .map(|argument| Self::parse(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                Self::difference(include, exclude)
            }
            _ => Err(ExplorerParseError::new(
                "path-expression.unknown-function",
                format!("unknown path-expression function: {}", call.name),
                0,
            )),
        }
    }

    /// Render the unique canonical path-expression text.
    #[must_use]
    pub fn canonical(&self) -> String {
        self.node.canonical()
    }

    /// Construct one literal canonical path expression.
    #[must_use]
    pub fn literal(path: SfmPath) -> Self {
        Self {
            node: PathExpressionNode::Literal(path),
        }
    }

    /// Construct a selection-membership dereference.
    ///
    /// # Errors
    ///
    /// Returns a typed failure unless the selector belongs to the selection
    /// domain.
    pub fn members(selector: EntitySelector) -> Result<Self, ExplorerParseError> {
        if selector.domain() != SelectorDomain::Selection {
            return Err(ExplorerParseError::new(
                "path-expression.members-domain",
                "members requires a selection-domain selector",
                0,
            ));
        }
        Self::new(PathExpressionNode::Members(selector))
    }

    /// Construct an immediate-children expression.
    #[must_use]
    pub fn children(expression: Self) -> Self {
        Self {
            node: PathExpressionNode::Children(Box::new(expression.node)),
        }
    }

    /// Construct a non-empty path union.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for no operands.
    pub fn union(expressions: Vec<Self>) -> Result<Self, ExplorerParseError> {
        Self::set_operation(expressions, true)
    }

    /// Construct a non-empty path intersection.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for no operands.
    pub fn intersection(expressions: Vec<Self>) -> Result<Self, ExplorerParseError> {
        Self::set_operation(expressions, false)
    }

    /// Construct one include-minus-exclusions path expression.
    ///
    /// # Errors
    ///
    /// Returns a typed failure for no exclusions.
    pub fn difference(include: Self, exclude: Vec<Self>) -> Result<Self, ExplorerParseError> {
        if exclude.is_empty() {
            return Err(ExplorerParseError::new(
                "path-expression.difference-arity",
                "difference requires at least one exclude expression",
                0,
            ));
        }
        Self::new(PathExpressionNode::Difference {
            include: Box::new(include.node),
            exclude: exclude
                .into_iter()
                .map(|expression| expression.node)
                .collect(),
        })
    }

    fn set_operation(expressions: Vec<Self>, union: bool) -> Result<Self, ExplorerParseError> {
        if expressions.is_empty() {
            return Err(ExplorerParseError::new(
                if union {
                    "path-expression.empty-union"
                } else {
                    "path-expression.empty-intersection"
                },
                "set operation requires at least one operand",
                0,
            ));
        }
        let nodes = expressions
            .into_iter()
            .map(|expression| expression.node)
            .collect();
        Self::new(if union {
            PathExpressionNode::Union(nodes)
        } else {
            PathExpressionNode::Intersection(nodes)
        })
    }

    fn new(node: PathExpressionNode) -> Result<Self, ExplorerParseError> {
        validate_path_expression_node(&node)?;
        Ok(Self { node })
    }
}

fn validate_path_expression_node(node: &PathExpressionNode) -> Result<(), ExplorerParseError> {
    match node {
        PathExpressionNode::Literal(_) => Ok(()),
        PathExpressionNode::Members(selector) => {
            if selector.domain() != SelectorDomain::Selection {
                return Err(ExplorerParseError::new(
                    "path-expression.members-domain",
                    "members requires a selection-domain selector",
                    0,
                ));
            }
            selector.validate()
        }
        PathExpressionNode::Children(expression) => validate_path_expression_node(expression),
        PathExpressionNode::Union(expressions) | PathExpressionNode::Intersection(expressions) => {
            if expressions.is_empty() {
                return Err(ExplorerParseError::new(
                    "path-expression.empty-set-operation",
                    "set operation requires at least one operand",
                    0,
                ));
            }
            for expression in expressions {
                validate_path_expression_node(expression)?;
            }
            Ok(())
        }
        PathExpressionNode::Difference { include, exclude } => {
            if exclude.is_empty() {
                return Err(ExplorerParseError::new(
                    "path-expression.difference-arity",
                    "difference requires at least one exclude expression",
                    0,
                ));
            }
            validate_path_expression_node(include)?;
            for expression in exclude {
                validate_path_expression_node(expression)?;
            }
            Ok(())
        }
    }
}

impl Display for PathExpression {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

fn parse_path_operands(
    call: &FunctionCall,
    empty_code: &'static str,
) -> Result<Vec<PathExpression>, ExplorerParseError> {
    if call.arguments.is_empty() {
        return Err(ExplorerParseError::new(
            empty_code,
            "set operation requires at least one operand",
            0,
        ));
    }
    call.arguments
        .iter()
        .map(|argument| PathExpression::parse(argument))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_expression_matches_java_fixture() {
        let canonical = concat!(
            "difference(union(file:///C:/a,registry://minecraft/item/),",
            "members(union(name(primary),id(selection-2))))"
        );
        let parsed = PathExpression::parse(canonical).expect("expression parses");
        assert_eq!(parsed.canonical(), canonical);
        assert_eq!(
            PathExpression::parse(canonical).expect("round trip"),
            parsed
        );
    }

    #[test]
    fn children_and_set_operations_are_typed_nodes() {
        let parsed = PathExpression::parse(concat!(
            "intersection(children(file:///C:/repo),",
            "union(file:///C:/repo/a,file:///C:/repo/b))"
        ))
        .expect("typed path expression");
        let PathExpressionNode::Intersection(expressions) = &parsed.node else {
            panic!("expected intersection");
        };
        assert!(matches!(expressions[0], PathExpressionNode::Children(_)));
        assert!(matches!(expressions[1], PathExpressionNode::Union(_)));
    }

    #[test]
    fn empty_and_malformed_expressions_fail_closed() {
        PathExpression::parse("union()").unwrap_err();
        PathExpression::parse("difference(file:///C:/a)").unwrap_err();
        PathExpression::parse("children(file:///C:/a,file:///C:/b)").unwrap_err();
        PathExpression::parse("union(file:///C:/a,)").unwrap_err();
        EntitySelector::parse(SelectorDomain::Explorer, "difference(all)").unwrap_err();
        EntitySelector::parse(SelectorDomain::Explorer, "id(raw space)").unwrap_err();
    }

    #[test]
    fn validating_constructors_prevent_invalid_programmatic_asts() {
        EntitySelector::focused(SelectorDomain::Selection).unwrap_err();
        EntitySelector::named(SelectorDomain::Explorer, "wrong-domain").unwrap_err();
        EntitySelector::union(SelectorDomain::Explorer, Vec::new()).unwrap_err();
        EntitySelector::difference(EntitySelector::all(SelectorDomain::Explorer), Vec::new())
            .unwrap_err();
        EntitySelector::union(
            SelectorDomain::Explorer,
            vec![EntitySelector::all(SelectorDomain::Selection)],
        )
        .unwrap_err();

        PathExpression::members(EntitySelector::all(SelectorDomain::Explorer)).unwrap_err();
        PathExpression::union(Vec::new()).unwrap_err();
        PathExpression::difference(
            PathExpression::literal(SfmPath::parse("file:///C:/a").expect("literal")),
            Vec::new(),
        )
        .unwrap_err();
    }
}
