use super::DefinitionAtPositionEngineCacheSnapshot;
use super::DefinitionAtPositionEngineLimits;
use super::cached_fact::CachedFact;
use super::fact_cache_key::FactCacheKey;
use crate::java_analysis::JavaFileFacts;
use eyre::Result;
use eyre::bail;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct FactCache {
    workspace_generation: Option<u64>,
    entries: BTreeMap<FactCacheKey, CachedFact>,
    retained_bytes: usize,
    access_clock: u64,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl FactCache {
    pub(super) fn prepare_generation(&mut self, generation: u64) -> Result<bool> {
        if let Some(current) = self
            .workspace_generation
            .filter(|&current| generation < current)
        {
            bail!(
                "definition request workspace generation {generation} is older than engine generation {}",
                current
            );
        }
        if self.workspace_generation != Some(generation) {
            self.entries.clear();
            self.retained_bytes = 0;
            self.workspace_generation = Some(generation);
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn replace_generation(&mut self, generation: u64) -> Result<bool> {
        if let Some(current) = self
            .workspace_generation
            .filter(|&current| generation < current)
        {
            bail!(
                "replacement workspace generation {generation} is older than engine generation {}",
                current
            );
        }
        if self.workspace_generation == Some(generation) {
            return Ok(false);
        }
        self.entries.clear();
        self.retained_bytes = 0;
        self.workspace_generation = Some(generation);
        Ok(true)
    }

    pub(super) fn get(&mut self, key: &FactCacheKey) -> Option<Arc<JavaFileFacts>> {
        self.access_clock = self.access_clock.saturating_add(1);
        let Some(entry) = self.entries.get_mut(key) else {
            self.misses = self.misses.saturating_add(1);
            return None;
        };
        entry.last_access = self.access_clock;
        self.hits = self.hits.saturating_add(1);
        Some(Arc::clone(&entry.facts))
    }

    pub(super) fn insert(
        &mut self,
        key: FactCacheKey,
        facts: Arc<JavaFileFacts>,
        retained_bytes: usize,
        limits: DefinitionAtPositionEngineLimits,
    ) {
        if self.workspace_generation != Some(key.workspace_generation)
            || retained_bytes > limits.max_fact_bytes
        {
            return;
        }
        self.access_clock = self.access_clock.saturating_add(1);
        if let Some(existing) = self.entries.remove(&key) {
            self.retained_bytes = self.retained_bytes.saturating_sub(existing.retained_bytes);
        }
        self.retained_bytes = self.retained_bytes.saturating_add(retained_bytes);
        self.entries.insert(
            key,
            CachedFact {
                facts,
                retained_bytes,
                last_access: self.access_clock,
            },
        );
        while self.entries.len() > limits.max_fact_entries
            || self.retained_bytes > limits.max_fact_bytes
        {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(key, entry)| (entry.last_access, *key))
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.retained_bytes = self.retained_bytes.saturating_sub(removed.retained_bytes);
                self.evictions = self.evictions.saturating_add(1);
            }
        }
    }

    pub(super) fn snapshot(&self) -> DefinitionAtPositionEngineCacheSnapshot {
        DefinitionAtPositionEngineCacheSnapshot {
            workspace_generation: self.workspace_generation,
            entries: self.entries.len().try_into().unwrap_or(u64::MAX),
            retained_bytes: self.retained_bytes.try_into().unwrap_or(u64::MAX),
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }
}
