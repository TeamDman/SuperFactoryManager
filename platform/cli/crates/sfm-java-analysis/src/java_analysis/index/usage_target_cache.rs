use super::cached_usage_target::CachedUsageTarget;
use super::usage_at_position_scan::UsageAtPositionScan;
use super::usage_retained_size::symbol_retained_bytes;
use crate::java_analysis::JavaSymbolIdentityOutput;
use std::collections::BTreeMap;
use std::sync::Arc;

const USAGE_TARGET_CACHE_MAX_ENTRIES: usize = 16;

const USAGE_TARGET_CACHE_MAX_RETAINED_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(super) struct UsageTargetCache {
    entries: BTreeMap<JavaSymbolIdentityOutput, CachedUsageTarget>,
    retained_bytes: usize,
    access_clock: u64,
    evictions: u64,
}

impl UsageTargetCache {
    pub(super) fn get(
        &mut self,
        target: &JavaSymbolIdentityOutput,
    ) -> Option<Arc<UsageAtPositionScan>> {
        self.access_clock = self.access_clock.saturating_add(1);
        let cached = self.entries.get_mut(target)?;
        cached.last_access = self.access_clock;
        Some(Arc::clone(&cached.scan))
    }

    pub(super) fn insert(
        &mut self,
        target: JavaSymbolIdentityOutput,
        scan: Arc<UsageAtPositionScan>,
    ) {
        self.access_clock = self.access_clock.saturating_add(1);
        if let Some(replaced) = self.entries.remove(&target) {
            self.retained_bytes = self.retained_bytes.saturating_sub(replaced.retained_bytes);
        }
        let retained_bytes = symbol_retained_bytes(&target).saturating_add(scan.retained_bytes());
        self.retained_bytes = self.retained_bytes.saturating_add(retained_bytes);
        self.entries.insert(
            target,
            CachedUsageTarget {
                scan,
                retained_bytes,
                last_access: self.access_clock,
            },
        );
        while self.entries.len() > USAGE_TARGET_CACHE_MAX_ENTRIES
            || self.retained_bytes > USAGE_TARGET_CACHE_MAX_RETAINED_BYTES
        {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(target, cached)| (cached.last_access, *target))
                .map(|(target, _)| target.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.retained_bytes = self.retained_bytes.saturating_sub(removed.retained_bytes);
                self.evictions = self.evictions.saturating_add(1);
            }
        }
    }

    pub(super) fn telemetry(&self) -> (u64, u64, u64) {
        (
            self.entries.len().try_into().unwrap_or(u64::MAX),
            self.retained_bytes.try_into().unwrap_or(u64::MAX),
            self.evictions,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::raw_usage;
    use super::super::usage_at_position_scan::UsageAtPositionScan;
    use super::USAGE_TARGET_CACHE_MAX_ENTRIES;
    use super::USAGE_TARGET_CACHE_MAX_RETAINED_BYTES;
    use super::UsageTargetCache;
    use std::sync::Arc;

    #[test]
    fn usage_target_cache_evicts_lru_entries_with_explicit_memory_bounds() {
        let mut cache = UsageTargetCache::default();
        let mut targets = Vec::new();
        for index in 0..=USAGE_TARGET_CACHE_MAX_ENTRIES {
            let mut usage = raw_usage(index);
            usage.target.name = format!("Target{index:02}");
            usage.target.qualified_name = format!("example.Target{index:02}");
            let target = usage.target.clone();
            let mut scan = UsageAtPositionScan::new();
            scan.record_usage(usage);
            cache.insert(target.clone(), Arc::new(scan));
            targets.push(target);
        }

        assert_eq!(cache.entries.len(), USAGE_TARGET_CACHE_MAX_ENTRIES);
        assert!(cache.retained_bytes <= USAGE_TARGET_CACHE_MAX_RETAINED_BYTES);
        assert_eq!(cache.evictions, 1);
        assert!(cache.get(&targets[0]).is_none());
        assert!(cache.get(targets.last().expect("last target")).is_some());
    }
}
