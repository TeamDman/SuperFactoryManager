use super::call_rule::CallRule;
use super::caller::Caller;
use super::caller_rule::CallerRule;
use super::java_descriptor::descriptor_matches;
use std::fs::read_to_string;
use std::path::Path;

/// Declarative source-call policy loaded from `platform/minecraft/sfm.audit_rules`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditRules {
    pub(super) deny_calls: Vec<CallRule>,
    pub(super) permitted_callers: Vec<CallerRule>,
}

impl AuditRules {
    /// # Errors
    ///
    /// Returns an error when the rule file cannot be read or does not use the audit-rule grammar.
    pub fn load(path: &Path) -> eyre::Result<Self> {
        let contents = read_to_string(path).map_err(|error| {
            eyre::eyre!("Failed to read audit rule file {}: {error}", path.display())
        })?;
        Self::parse(&contents).map_err(|error| {
            eyre::eyre!(
                "Failed to parse audit rule file {}: {error}",
                path.display()
            )
        })
    }

    ///
    /// # Errors
    /// Fails if audit rules or source inputs cannot be read or parsed.
    pub fn parse(contents: &str) -> Result<Self, String> {
        let mut deny_calls = Vec::new();
        let mut permitted_callers = Vec::new();
        for (line_index, source_line) in contents.lines().enumerate() {
            let line = source_line
                .split_once('#')
                .map_or(source_line, |(before_comment, _)| before_comment)
                .trim();
            if line.is_empty() {
                continue;
            }
            let parts = line.split_ascii_whitespace().collect::<Vec<_>>();
            if parts.len() != 5 {
                return Err(format!(
                    "line {} must have five fields, found {line:?}",
                    line_index + 1
                ));
            }
            match (parts[0], parts[1]) {
                ("DENY", "CALL") => deny_calls.push(CallRule {
                    owner: parts[2].to_string(),
                    member: parts[3].to_string(),
                    descriptor: parts[4].to_string(),
                }),
                ("PERMIT", "CALLER") => permitted_callers.push(CallerRule {
                    owner: parts[2].to_string(),
                    member: parts[3].to_string(),
                    descriptor: parts[4].to_string(),
                }),
                _ => {
                    return Err(format!(
                        "line {} must begin with `DENY CALL` or `PERMIT CALLER`, found {line:?}",
                        line_index + 1
                    ));
                }
            }
        }
        if deny_calls.is_empty() {
            return Err("expected at least one `DENY CALL` rule".to_string());
        }
        Ok(Self {
            deny_calls,
            permitted_callers,
        })
    }

    pub(super) fn denied_rule(
        &self,
        owner: &str,
        member: &str,
        descriptor: Option<&str>,
    ) -> Option<&CallRule> {
        self.deny_calls.iter().find(|rule| {
            rule.owner == owner
                && wildcard_matches(member, &rule.member)
                && descriptor_matches(&rule.descriptor, descriptor)
        })
    }

    pub(super) fn is_permitted_caller(&self, caller: &Caller) -> bool {
        self.permitted_callers.iter().any(|rule| {
            rule.owner == caller.owner
                && wildcard_matches(&caller.member, &rule.member)
                && descriptor_matches(&rule.descriptor, caller.descriptor.as_deref())
        })
    }
}

pub(super) fn wildcard_matches(candidate: &str, pattern: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    candidate == pattern
}
