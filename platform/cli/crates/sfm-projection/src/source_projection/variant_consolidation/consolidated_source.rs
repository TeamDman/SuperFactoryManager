use super::consolidation_stats::ConsolidationStats;
use super::membership_rule::MembershipRule;

#[derive(Clone, Debug)]
pub struct ConsolidatedSource {
    /// None only when all witnesses omit the file.
    pub template: Option<String>,
    pub membership: MembershipRule,
    pub statistics: ConsolidationStats,
}
