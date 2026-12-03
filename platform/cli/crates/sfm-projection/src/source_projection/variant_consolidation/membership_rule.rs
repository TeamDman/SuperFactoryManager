use super::context_selector::ContextSelector;
use super::selection_rule::SelectionRule;
use super::selection_rule::evaluate_rule;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Evaluate membership before rendering: an absent file is not empty Java.
#[derive(Clone, Debug)]
pub struct MembershipRule {
    pub decision: SelectionRule<bool>,
    pub(super) witnessed_contexts: BTreeSet<ContextSelector>,
    pub(super) registered_features: BTreeSet<String>,
    pub(super) allow_unseen_features: bool,
}

impl MembershipRule {
    /// Refuse unseen selectors rather than selecting a nearest historic source.
    /// Identical, universally present text may accept new known-flag combinations.
    ///
    /// # Errors
    /// Fails for unknown versions, changed feature registrations, unwitnessed
    /// combinations for conditional sources, or a malformed decision.
    pub fn includes(
        &self,
        minecraft_version: &str,
        features: &BTreeMap<String, bool>,
    ) -> Result<bool> {
        ensure!(
            features.keys().cloned().collect::<BTreeSet<_>>() == self.registered_features,
            "consolidated source feature registration differs from its reviewed witnesses"
        );
        ensure!(
            self.witnessed_contexts
                .iter()
                .any(|context| context.minecraft_version == minecraft_version),
            "unwitnessed consolidated Minecraft version '{minecraft_version}'"
        );
        if !self.allow_unseen_features {
            ensure!(
                self.witnessed_contexts.contains(&ContextSelector {
                    minecraft_version: minecraft_version.to_owned(),
                    features: features.clone(),
                }),
                "unwitnessed consolidated feature combination for Minecraft {minecraft_version}"
            );
        }
        evaluate_rule(&self.decision, minecraft_version, features).copied()
    }
}
