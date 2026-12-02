use super::usage_retained_size::span_retained_bytes;
use super::usage_retained_size::symbol_retained_bytes;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::usage_at_position::USAGE_AT_POSITION_MAX_RESULTS;
use std::collections::BTreeSet;

pub(super) const USAGE_AT_POSITION_MAX_DIAGNOSTICS: usize = 512;

#[derive(Clone, Debug)]
pub(super) struct UsageAtPositionScan {
    pub(super) usages: BTreeSet<JavaSymbolUsageOutput>,
    pub(super) diagnostics: BTreeSet<JavaAnalysisDiagnosticOutput>,
    pub(super) discarded_candidate_count: u64,
}

impl UsageAtPositionScan {
    pub(super) fn new() -> Self {
        Self {
            usages: BTreeSet::new(),
            diagnostics: BTreeSet::new(),
            discarded_candidate_count: 0,
        }
    }

    pub(super) fn record_usage(&mut self, usage: JavaSymbolUsageOutput) {
        if self.usages.contains(&usage) {
            return;
        }
        if self.usages.len() < USAGE_AT_POSITION_MAX_RESULTS {
            self.usages.insert(usage);
            return;
        }
        let replace_largest = self.usages.last().is_some_and(|largest| usage < *largest);
        if replace_largest {
            self.usages.pop_last();
            self.usages.insert(usage);
        }
        self.discarded_candidate_count = self.discarded_candidate_count.saturating_add(1);
    }

    pub(super) fn record_diagnostic(&mut self, diagnostic: JavaAnalysisDiagnosticOutput) {
        if self.diagnostics.contains(&diagnostic) {
            return;
        }
        if self.diagnostics.len() < USAGE_AT_POSITION_MAX_DIAGNOSTICS {
            self.diagnostics.insert(diagnostic);
            return;
        }
        let replace_largest = self
            .diagnostics
            .last()
            .is_some_and(|largest| diagnostic < *largest);
        if replace_largest {
            self.diagnostics.pop_last();
            self.diagnostics.insert(diagnostic);
        }
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.discarded_candidate_count = self
            .discarded_candidate_count
            .saturating_add(other.discarded_candidate_count);
        for usage in other.usages {
            self.record_usage(usage);
        }
        for diagnostic in other.diagnostics {
            self.record_diagnostic(diagnostic);
        }
    }

    pub(super) fn retained_bytes(&self) -> usize {
        size_of::<Self>()
            .saturating_add(self.usages.iter().map(usage_retained_bytes).sum::<usize>())
            .saturating_add(
                self.diagnostics
                    .iter()
                    .map(diagnostic_retained_bytes)
                    .sum::<usize>(),
            )
    }
}

fn usage_retained_bytes(usage: &JavaSymbolUsageOutput) -> usize {
    size_of::<JavaSymbolUsageOutput>()
        .saturating_add(symbol_retained_bytes(&usage.target))
        .saturating_add(span_retained_bytes(&usage.span))
}

fn diagnostic_retained_bytes(diagnostic: &JavaAnalysisDiagnosticOutput) -> usize {
    size_of::<JavaAnalysisDiagnosticOutput>()
        .saturating_add(diagnostic.code.capacity())
        .saturating_add(diagnostic.message.capacity())
        .saturating_add(diagnostic.span.as_ref().map_or(0, span_retained_bytes))
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::raw_usage;
    use super::UsageAtPositionScan;
    use crate::java_analysis::usage_at_position::USAGE_AT_POSITION_MAX_RESULTS;

    #[test]
    fn usage_scan_retains_a_deterministic_bounded_set_under_adversarial_volume() {
        let mut forward = UsageAtPositionScan::new();
        let mut reverse = UsageAtPositionScan::new();
        let candidate_count = USAGE_AT_POSITION_MAX_RESULTS * 8;
        for index in 0..candidate_count {
            forward.record_usage(raw_usage(index));
        }
        for index in (0..candidate_count).rev() {
            reverse.record_usage(raw_usage(index));
        }

        assert_eq!(forward.usages.len(), USAGE_AT_POSITION_MAX_RESULTS);
        assert_eq!(reverse.usages.len(), USAGE_AT_POSITION_MAX_RESULTS);
        assert_eq!(forward.usages, reverse.usages);
        assert_eq!(
            forward.discarded_candidate_count,
            u64::try_from(candidate_count - USAGE_AT_POSITION_MAX_RESULTS).expect("fixture count")
        );
        assert_eq!(
            reverse.discarded_candidate_count,
            u64::try_from(candidate_count - USAGE_AT_POSITION_MAX_RESULTS).expect("fixture count")
        );
    }
}
