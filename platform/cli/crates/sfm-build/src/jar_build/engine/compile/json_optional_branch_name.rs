use crate::branch_targets::BranchName;
use facet::Facet;

// Optional wire fields retain the old string representation and ordering when
// Some. Catalog targets never fabricate a BranchName or a worktree-path alias.
#[derive(Clone, Debug, Facet)]
#[facet(transparent)]
pub(crate) struct JsonOptionalBranchName(pub(crate) Option<String>);

impl TryFrom<&Option<BranchName>> for JsonOptionalBranchName {
    type Error = String;
    fn try_from(value: &Option<BranchName>) -> Result<Self, Self::Error> {
        Ok(Self(
            value.as_ref().map(|branch| branch.as_str().to_owned()),
        ))
    }
}

impl TryFrom<JsonOptionalBranchName> for Option<BranchName> {
    type Error = String;
    fn try_from(value: JsonOptionalBranchName) -> Result<Self, Self::Error> {
        Ok(value.0.map(BranchName::from))
    }
}
