use super::Bindings;
use super::is_identifier;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::mem::take;

const MAX_TERMS: usize = 32;

/// Disjunction of conjunctions of boolean fields. AND binds more tightly than OR.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(opaque, proxy = String)]
pub struct Condition {
    // Inventory identities include the original spelling, including whitespace.
    source: String,
    groups: Vec<Vec<Flag>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Flag {
    path: String,
    negated: bool,
}

enum Token<'a> {
    Flag { path: &'a str, negated: bool },
    And,
    Or,
}

impl<'a> Token<'a> {
    fn lex(word: &'a str) -> Result<Self> {
        match word {
            "and" => Ok(Self::And),
            "or" => Ok(Self::Or),
            _ => {
                let (negated, path) = match word.strip_prefix('!') {
                    Some(path) => (true, path),
                    None => (false, word),
                };
                ensure!(
                    path.split_once('.').is_some_and(|(scope, name)| {
                        matches!(scope, "features" | "targets") && is_identifier(name)
                    }),
                    "invalid condition '{word}'; expected features.<id> or targets.<id>"
                );
                Ok(Self::Flag { path, negated })
            }
        }
    }
}

impl TryFrom<String> for Condition {
    type Error = eyre::Report;

    fn try_from(source: String) -> Result<Self> {
        let mut tokens = source.split_whitespace().map(Token::lex);
        let mut groups = Vec::new();
        let mut group = Vec::new();
        for _ in 0..MAX_TERMS {
            let Some(Token::Flag { path, negated }) = tokens.next().transpose()? else {
                return Err(eyre!("expected a boolean field"));
            };
            group.push(Flag {
                path: path.to_owned(),
                negated,
            });
            match tokens.next().transpose()? {
                Some(Token::And) => {}
                Some(Token::Or) => groups.push(take(&mut group)),
                None => {
                    groups.push(group);
                    return Ok(Self { source, groups });
                }
                Some(Token::Flag { .. }) => {
                    return Err(eyre!("expected 'and' or 'or' between fields"));
                }
            }
        }
        Err(eyre!("condition exceeds {MAX_TERMS} boolean fields"))
    }
}

impl From<&Condition> for String {
    fn from(condition: &Condition) -> Self {
        condition.source.clone()
    }
}

impl Condition {
    ///
    /// # Errors
    /// Returns an error if the condition syntax is invalid.
    pub fn parse(source: &str) -> Result<Self> {
        Self::try_from(source.to_owned())
    }

    pub fn operands(&self) -> impl Iterator<Item = &str> {
        self.groups.iter().flatten().map(|flag| flag.path.as_str())
    }

    ///
    /// # Errors
    /// Returns an error if a condition refers to an unknown or invalid binding.
    pub fn evaluate(&self, bindings: &Bindings) -> Result<bool> {
        let mut result = false;
        for group in &self.groups {
            let mut matches = true;
            for flag in group {
                // Validate every operand, including unreachable alternatives.
                matches &= bindings.boolean(&flag.path)? != flag.negated;
            }
            result |= matches;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn and_precedes_or_and_every_operand_must_exist() -> Result<()> {
        let data = BTreeMap::from([("features", BTreeMap::from([("a", true), ("b", false)]))]);
        let bindings = Bindings::reflect(&data)?;
        assert!(Condition::parse("features.a or features.b and features.b")?.evaluate(&bindings)?);
        assert!(
            !Condition::parse("features.a and !features.a or features.b")?.evaluate(&bindings)?
        );
        assert!(
            Condition::parse("features.a or features.unknown")?
                .evaluate(&bindings)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn invalid_tokens_and_unbounded_chains_fail_at_parse_time() {
        for source in [
            "",
            "and",
            "features.x or",
            "foo.bar",
            "features.a != false",
            "features..x",
            "targets.1_21",
            "features.a features.b",
            "features.a !and features.b",
        ] {
            assert!(Condition::parse(source).is_err(), "{source}");
        }
        assert!(Condition::parse(&["features.a"; 32].join(" and ")).is_ok());
        assert!(Condition::parse(&["features.a"; 33].join(" or ")).is_err());
    }
}
