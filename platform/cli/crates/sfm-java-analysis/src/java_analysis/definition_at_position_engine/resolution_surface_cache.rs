use super::cached_resolution_surface::CachedResolutionSurface;
use super::definition_at_position_engine_limits::DEFAULT_DEFINITION_ENGINE_MAX_RESOLUTION_SURFACES;
use super::resolution_surface_cache_key::ResolutionSurfaceCacheKey;
use super::resolution_surface_handle::ResolutionSurfaceHandle;
use super::usage_resolution_slot::UsageResolutionSlot;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct ResolutionSurfaceCache {
    pub(super) entries: BTreeMap<ResolutionSurfaceCacheKey, CachedResolutionSurface>,
    access_clock: u64,
    pub(super) hits: u64,
    pub(super) misses: u64,
}

impl ResolutionSurfaceCache {
    pub(super) fn get(
        &mut self,
        key: &ResolutionSurfaceCacheKey,
    ) -> Option<ResolutionSurfaceHandle> {
        self.access_clock = self.access_clock.saturating_add(1);
        let Some(entry) = self.entries.get_mut(key) else {
            self.misses = self.misses.saturating_add(1);
            return None;
        };
        entry.last_access = self.access_clock;
        self.hits = self.hits.saturating_add(1);
        Some((Arc::clone(&entry.surface), Arc::clone(&entry.usages)))
    }

    pub(super) fn insert(
        &mut self,
        key: ResolutionSurfaceCacheKey,
        surface: Arc<JavaDefinitionResolutionSurface>,
        usages: UsageResolutionSlot,
    ) {
        self.access_clock = self.access_clock.saturating_add(1);
        self.entries.insert(
            key,
            CachedResolutionSurface {
                surface,
                usages,
                last_access: self.access_clock,
            },
        );
        while self.entries.len() > DEFAULT_DEFINITION_ENGINE_MAX_RESOLUTION_SURFACES {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(key, entry)| (entry.last_access, *key))
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }
}
