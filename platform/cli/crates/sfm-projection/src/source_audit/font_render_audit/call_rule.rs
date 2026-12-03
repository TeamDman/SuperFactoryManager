#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CallRule {
    pub(super) owner: String,
    pub(super) member: String,
    pub(super) descriptor: String,
}

pub(super) fn format_rule(rule: &CallRule) -> String {
    format!(
        "DENY CALL {} {} {}",
        rule.owner, rule.member, rule.descriptor
    )
}

pub(super) fn format_matched_call(
    owner: &str,
    member: &str,
    descriptor: Option<&str>,
    rule: &CallRule,
) -> String {
    format!(
        "{owner} {member} {}",
        descriptor.unwrap_or(&rule.descriptor)
    )
}
