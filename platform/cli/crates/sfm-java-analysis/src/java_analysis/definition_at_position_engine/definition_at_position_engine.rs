use super::DefinitionAtPositionEngineCacheSnapshot;
use super::DefinitionAtPositionEngineConfigurationError;
use super::DefinitionAtPositionEngineLimits;
use super::DefinitionAtPositionEngineOutput;
use super::DefinitionAtPositionEngineTelemetry;
use super::DefinitionDependencySourceRoot;
use super::JavaInteractionMapEngineOutput;
use super::UsageAtPositionEngineOutput;
use super::acquired_resolution_surface::AcquiredResolutionSurface;
use super::contributed_address;
use super::definition_fact_snapshot::DefinitionFactSnapshot;
use super::definition_source_snapshot::DefinitionSourceSnapshot;
use super::fact_cache::FactCache;
use super::fact_cache_key::FactCacheKey;
use super::java_interaction_semantic_identity::java_interaction_semantic_identity;
use super::resolution_surface_cache::ResolutionSurfaceCache;
use super::resolution_surface_cache_key::ResolutionSurfaceCacheKey;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DefinitionAtPositionOutcome;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionAtPositionResult;
use crate::java_analysis::DefinitionSourceSpanOutput;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::DependencySymbolIndexQueryOutput;
use crate::java_analysis::JavaDefinitionLinker;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use crate::java_analysis::JavaDependencyResolutionDefinition;
use crate::java_analysis::JavaFileFactDetail;
use crate::java_analysis::JavaFileFacts;
use crate::java_analysis::JavaFileFactsInput;
use crate::java_analysis::JavaInteractionFileOutput;
use crate::java_analysis::JavaInteractionFileState;
use crate::java_analysis::JavaInteractionMapRequest;
use crate::java_analysis::JavaInteractionMapResult;
use crate::java_analysis::JavaLiveDefinitionSurface;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::JavaUsageResolutionSurface;
use crate::java_analysis::JavaUsageResolutionTelemetry;
use crate::java_analysis::JavaUsageSourceSnapshot;
use crate::java_analysis::UsageAtPositionRequest;
use crate::java_analysis::UsageAtPositionResult;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::build_java_interaction_map;
use crate::java_analysis::content_hash_with_expected_algorithm;
use crate::java_analysis::extract_java_file_facts_from_text_with_detail;
use crate::java_analysis::jdk_resolution_definitions;
use crate::java_analysis::normalize_definition_at_position_context;
use crate::java_analysis::normalize_usage_at_position_context;
use crate::java_analysis::sha256_content_hash;
use crate::java_analysis::usage_at_position::USAGE_AT_POSITION_MAX_ENCODED_BYTES;
use crate::java_analysis::usage_at_position::USAGE_AT_POSITION_MAX_RESULTS;
use crate::java_analysis::validate_definition_document_projection;
use crate::java_analysis::validate_definition_request_workspace_identity;
use blake3::Hasher;
use eyre::Result as EyreResult;
use eyre::bail;
use eyre::eyre;
use rayon::iter::IndexedParallelIterator;
use rayon::iter::IntoParallelRefIterator;
use rayon::iter::ParallelIterator;
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::sync::TryLockError;
use std::thread::park_timeout;
use std::time::Duration;
use std::time::Instant;

/// Thread-safe warm definition engine retaining immutable per-content Java facts.
///
/// Every request still supplies and validates its complete current document.
/// Unchanged files reuse owned facts, changed content receives a distinct key,
/// and a workspace-generation replacement drops every retained key atomically.
pub struct DefinitionAtPositionEngine {
    workspace: JavaSourceWorkspace,
    dependencies: Option<DependencyJavaSymbolIndexBody>,
    dependency_index: Option<DependencySymbolIndexQueryOutput>,
    external_resolution: Vec<JavaDependencyResolutionDefinition>,
    dependency_source_roots: Vec<DefinitionDependencySourceRoot>,
    limits: DefinitionAtPositionEngineLimits,
    cache: Mutex<FactCache>,
    resolution_cache: Mutex<ResolutionSurfaceCache>,
    /// Single-flight gate for cold linked-surface construction. Cache hits
    /// hold this only long enough to perform the lookup; cache misses retain it
    /// through fact collection/linking/publication so two concurrent requests
    /// cannot duplicate the largest retained analysis object.
    resolution_build: Mutex<()>,
}

impl DefinitionAtPositionEngine {
    /// Construct one reusable engine over a resolved workspace and immutable dependency body.
    ///
    /// # Errors
    ///
    /// Returns an error when a cache bound is zero.
    pub fn new(
        workspace: JavaSourceWorkspace,
        dependencies: Option<DependencyJavaSymbolIndexBody>,
        dependency_index: Option<DependencySymbolIndexQueryOutput>,
        limits: DefinitionAtPositionEngineLimits,
    ) -> Result<Self, DefinitionAtPositionEngineConfigurationError> {
        Self::new_with_dependency_source_roots(
            workspace,
            dependencies,
            dependency_index,
            Vec::new(),
            limits,
        )
    }

    /// Construct a reusable engine that can also witness already-acquired
    /// dependency sources without adding them to the live parse surface.
    ///
    /// # Errors
    ///
    /// Returns an error when a cache bound is zero.
    pub fn new_with_dependency_source_roots(
        workspace: JavaSourceWorkspace,
        dependencies: Option<DependencyJavaSymbolIndexBody>,
        dependency_index: Option<DependencySymbolIndexQueryOutput>,
        mut dependency_source_roots: Vec<DefinitionDependencySourceRoot>,
        limits: DefinitionAtPositionEngineLimits,
    ) -> Result<Self, DefinitionAtPositionEngineConfigurationError> {
        if limits.max_fact_entries == 0 {
            return Err(DefinitionAtPositionEngineConfigurationError::ZeroMaximumFactEntries);
        }
        if limits.max_fact_bytes == 0 {
            return Err(DefinitionAtPositionEngineConfigurationError::ZeroMaximumFactBytes);
        }
        let mut external_resolution = dependencies
            .iter()
            .flat_map(|body| &body.definitions)
            .filter(|definition| {
                matches!(
                    definition.symbol.kind,
                    JavaSymbolKind::Class
                        | JavaSymbolKind::Interface
                        | JavaSymbolKind::Enum
                        | JavaSymbolKind::Record
                        | JavaSymbolKind::Annotation
                )
            })
            .map(|definition| JavaDependencyResolutionDefinition {
                symbol: definition.symbol.clone(),
                source_set: definition.identifier_span.source_set.clone(),
            })
            .collect::<Vec<_>>();
        external_resolution.sort();
        external_resolution.dedup();
        dependency_source_roots.sort_by(|left, right| {
            (
                &left.report_prefix,
                &left.source_set,
                &left.root_id,
                &left.canonical_absolute_path,
            )
                .cmp(&(
                    &right.report_prefix,
                    &right.source_set,
                    &right.root_id,
                    &right.canonical_absolute_path,
                ))
        });
        dependency_source_roots.dedup();
        Ok(Self {
            workspace,
            dependencies,
            dependency_index,
            external_resolution,
            dependency_source_roots,
            limits,
            cache: Mutex::new(FactCache::default()),
            resolution_cache: Mutex::new(ResolutionSurfaceCache::default()),
            resolution_build: Mutex::new(()),
        })
    }

    /// Atomically replace the accepted workspace generation and clear retained facts.
    ///
    /// # Errors
    ///
    /// Returns an error when `generation` moves backwards.
    pub fn replace_workspace_generation(&self, generation: u64) -> EyreResult<bool> {
        let replaced = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace_generation(generation)?;
        if replaced {
            self.resolution_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        }
        Ok(replaced)
    }

    #[must_use]
    pub fn cache_snapshot(&self) -> DefinitionAtPositionEngineCacheSnapshot {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot()
    }

    fn prepare_workspace_generation(&self, generation: u64) -> EyreResult<()> {
        let replaced = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .prepare_generation(generation)?;
        if replaced {
            self.resolution_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        }
        Ok(())
    }

    fn resolution_cache_counts(&self) -> (u64, u64) {
        let cache = self
            .resolution_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        (cache.hits, cache.misses)
    }

    fn lock_resolution_build<'engine>(
        &'engine self,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<MutexGuard<'engine, ()>> {
        loop {
            match self.resolution_build.try_lock() {
                Ok(guard) => return Ok(guard),
                Err(TryLockError::WouldBlock) => {
                    cancellation_token.bail_if_cancelled()?;
                    park_timeout(Duration::from_millis(2));
                }
                Err(TryLockError::Poisoned(poisoned)) => {
                    return Ok(poisoned.into_inner());
                }
            }
        }
    }

    fn resolution_surface_cache_key(
        workspace_generation: u64,
        keys: &[FactCacheKey],
    ) -> ResolutionSurfaceCacheKey {
        let mut hasher = Hasher::new();
        hasher.update(&workspace_generation.to_le_bytes());
        for key in keys {
            hasher.update(&key.sequence.to_le_bytes());
            for field in [
                key.root_id.as_str(),
                key.root_relative_path.as_str(),
                key.report_path.as_str(),
                key.source_set.as_str(),
                key.content_hash.as_str(),
            ] {
                let length = u64::try_from(field.len()).unwrap_or(u64::MAX);
                hasher.update(&length.to_le_bytes());
                hasher.update(field.as_bytes());
            }
        }
        ResolutionSurfaceCacheKey {
            workspace_generation,
            fact_fingerprint: format!("blake3:{}", hasher.finalize().to_hex()),
        }
    }

    fn acquire_resolution_surface(
        &self,
        workspace_generation: u64,
        source_snapshot: &DefinitionSourceSnapshot,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<AcquiredResolutionSurface> {
        let surface_key =
            Self::resolution_surface_cache_key(workspace_generation, &source_snapshot.keys);
        let _single_flight = self.lock_resolution_build(cancellation_token)?;
        if let Some((surface, usage_slot)) = self
            .resolution_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&surface_key)
        {
            return Ok(AcquiredResolutionSurface {
                surface,
                usage_slot,
                fact_parse_micros: 0,
                link_micros: 0,
                reparsed_files: 0,
            });
        }

        let DefinitionFactSnapshot {
            facts,
            fact_parse_micros,
            reparsed_files,
        } = self.collect_facts(source_snapshot, cancellation_token)?;
        let source_files = facts.len();
        let (live, link_micros) = self.link_facts(facts, source_files, cancellation_token)?;
        cancellation_token.bail_if_cancelled()?;
        let surface = JavaDefinitionResolutionSurface::build(
            &self.workspace,
            &live,
            self.dependencies.as_ref(),
        );
        // References are target-lazy. Definition requests retain only this
        // linked declaration surface; the first reference request initializes
        // the bounded target cache behind the shared slot.
        let usage_slot = Arc::new(Mutex::new(None));
        self.resolution_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(surface_key, Arc::clone(&surface), Arc::clone(&usage_slot));
        Ok(AcquiredResolutionSurface {
            surface,
            usage_slot,
            fact_parse_micros,
            link_micros,
            reparsed_files,
        })
    }

    /// Analyze one immutable request while returning privacy-safe stage evidence.
    ///
    /// # Errors
    ///
    /// Returns an error for source I/O, parsing/linking failure, cancellation,
    /// or a stale engine generation. Request-contract failures remain typed results.
    pub fn analyze_with_telemetry(
        &self,
        request: &DefinitionAtPositionRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<DefinitionAtPositionEngineOutput> {
        let started = Instant::now();
        if let Some(result) = self.request_rejection(request)? {
            return Ok(DefinitionAtPositionEngineOutput {
                result,
                telemetry: self.empty_telemetry(started),
            });
        }
        cancellation_token.bail_if_cancelled()?;
        self.prepare_workspace_generation(request.workspace.workspace_generation)?;
        let before_cache = self.cache_snapshot();
        let (before_resolution_hits, before_resolution_misses) = self.resolution_cache_counts();
        let source_snapshot = self.collect_source_snapshot(request, cancellation_token)?;
        let source_snapshot_micros = source_snapshot.source_snapshot_micros;
        let AcquiredResolutionSurface {
            surface,
            fact_parse_micros,
            link_micros,
            reparsed_files,
            ..
        } = self.acquire_resolution_surface(
            request.workspace.workspace_generation,
            &source_snapshot,
            cancellation_token,
        )?;
        let (result, lookup_micros) = self.lookup(request, &surface, cancellation_token)?;
        let after_cache = self.cache_snapshot();
        let (after_resolution_hits, after_resolution_misses) = self.resolution_cache_counts();
        let resolution_cache_entries = self
            .resolution_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .len()
            .try_into()
            .unwrap_or(u64::MAX);
        let (resolution_types, resolution_fields, resolution_methods) =
            surface.declaration_counts();
        Ok(DefinitionAtPositionEngineOutput {
            result,
            telemetry: DefinitionAtPositionEngineTelemetry {
                source_snapshot_micros,
                fact_parse_micros,
                link_micros,
                lookup_micros,
                total_micros: duration_micros(started.elapsed()),
                fact_cache_hits: after_cache.hits.saturating_sub(before_cache.hits),
                fact_cache_misses: after_cache.misses.saturating_sub(before_cache.misses),
                resolution_cache_hits: after_resolution_hits.saturating_sub(before_resolution_hits),
                resolution_cache_misses: after_resolution_misses
                    .saturating_sub(before_resolution_misses),
                resolution_cache_entries,
                resolution_declarations: surface.declaration_count().try_into().unwrap_or(u64::MAX),
                resolution_types: resolution_types.try_into().unwrap_or(u64::MAX),
                resolution_fields: resolution_fields.try_into().unwrap_or(u64::MAX),
                resolution_methods: resolution_methods.try_into().unwrap_or(u64::MAX),
                usage_index_build_micros: 0,
                usage_index_cache_hits: 0,
                usage_index_candidate_files: 0,
                usage_index_parsed_files: 0,
                usage_index_retained_rows: 0,
                usage_index_cache_entries: 0,
                usage_index_cache_retained_bytes: 0,
                usage_index_cache_evictions: 0,
                reparsed_files,
                source_files: self.workspace.files.len().try_into().unwrap_or(u64::MAX),
                cache: after_cache,
            },
        })
    }

    /// Analyze one usage-at-position request while sharing the same immutable
    /// facts and linked resolution surface as definition requests.
    ///
    /// # Errors
    ///
    /// Returns an error when the request is invalid, the immutable source
    /// snapshot cannot be collected, analysis is cancelled, or linking fails.
    pub fn analyze_usages_with_telemetry(
        &self,
        request: &UsageAtPositionRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<UsageAtPositionEngineOutput> {
        let started = Instant::now();
        if let Some(result) = self.usage_request_rejection(request)? {
            return Ok(UsageAtPositionEngineOutput {
                result,
                telemetry: self.empty_telemetry(started),
            });
        }
        let definition_request = request.as_definition_request();
        cancellation_token.bail_if_cancelled()?;
        self.prepare_workspace_generation(request.workspace.workspace_generation)?;
        let before_cache = self.cache_snapshot();
        let (before_resolution_hits, before_resolution_misses) = self.resolution_cache_counts();
        let source_snapshot =
            self.collect_source_snapshot(&definition_request, cancellation_token)?;
        let source_snapshot_micros = source_snapshot.source_snapshot_micros;
        let AcquiredResolutionSurface {
            surface,
            usage_slot,
            fact_parse_micros,
            link_micros,
            reparsed_files,
        } = self.acquire_resolution_surface(
            request.workspace.workspace_generation,
            &source_snapshot,
            cancellation_token,
        )?;
        let (usage_surface, usage_index_build_micros, usage_index_cache_hits) = {
            // Serialize only first-use construction for this linked surface.
            // Definition requests never acquire this lock, while concurrent
            // usage requests share one completed index instead of multiplying
            // the workspace parse and its retained allocator pressure.
            let mut slot = usage_slot.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(cached) = slot.as_ref() {
                (Arc::clone(cached), 0_u64, 0_u64)
            } else {
                let usage_index_started = Instant::now();
                let built = JavaUsageResolutionSurface::new()?;
                let build_micros = duration_micros(usage_index_started.elapsed());
                *slot = Some(Arc::clone(&built));
                (built, build_micros, 0_u64)
            }
        };
        let (result, lookup_micros, usage_resolution_telemetry) = self.lookup_usages(
            request,
            &surface,
            &usage_surface,
            &source_snapshot,
            cancellation_token,
        )?;
        let usage_index_build_micros =
            usage_index_build_micros.saturating_add(usage_resolution_telemetry.target_build_micros);
        let usage_index_cache_hits =
            usage_index_cache_hits.saturating_add(usage_resolution_telemetry.target_cache_hits);
        let after_cache = self.cache_snapshot();
        let (after_resolution_hits, after_resolution_misses) = self.resolution_cache_counts();
        let resolution_cache_entries = self
            .resolution_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .len()
            .try_into()
            .unwrap_or(u64::MAX);
        let (resolution_types, resolution_fields, resolution_methods) =
            surface.declaration_counts();
        Ok(UsageAtPositionEngineOutput {
            result,
            telemetry: DefinitionAtPositionEngineTelemetry {
                source_snapshot_micros,
                fact_parse_micros,
                link_micros,
                lookup_micros,
                total_micros: duration_micros(started.elapsed()),
                fact_cache_hits: after_cache.hits.saturating_sub(before_cache.hits),
                fact_cache_misses: after_cache.misses.saturating_sub(before_cache.misses),
                resolution_cache_hits: after_resolution_hits.saturating_sub(before_resolution_hits),
                resolution_cache_misses: after_resolution_misses
                    .saturating_sub(before_resolution_misses),
                resolution_cache_entries,
                resolution_declarations: surface.declaration_count().try_into().unwrap_or(u64::MAX),
                resolution_types: resolution_types.try_into().unwrap_or(u64::MAX),
                resolution_fields: resolution_fields.try_into().unwrap_or(u64::MAX),
                resolution_methods: resolution_methods.try_into().unwrap_or(u64::MAX),
                usage_index_build_micros,
                usage_index_cache_hits,
                usage_index_candidate_files: usage_resolution_telemetry.candidate_files,
                usage_index_parsed_files: usage_resolution_telemetry.parsed_files,
                usage_index_retained_rows: usage_resolution_telemetry.retained_rows,
                usage_index_cache_entries: usage_resolution_telemetry.cache_entries,
                usage_index_cache_retained_bytes: usage_resolution_telemetry.cache_retained_bytes,
                usage_index_cache_evictions: usage_resolution_telemetry.cache_evictions,
                reparsed_files,
                source_files: self.workspace.files.len().try_into().unwrap_or(u64::MAX),
                cache: after_cache,
            },
        })
    }

    /// Build one generation-tagged, paged semantic interaction map while
    /// sharing the same immutable facts and linked resolution surface as
    /// definition/reference queries.
    ///
    /// # Errors
    ///
    /// Returns an error for source I/O, cancellation, parsing/linking failure,
    /// or an encoded page that cannot satisfy the caller's declared bound.
    /// Contract failures remain typed `invalid-request` results.
    #[expect(
        clippy::too_many_lines,
        reason = "the interaction-map transaction keeps validation, cancellation, cache deltas, and telemetry in one auditable sequence"
    )]
    pub fn analyze_interaction_map_with_telemetry(
        &self,
        request: &JavaInteractionMapRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<JavaInteractionMapEngineOutput> {
        let started = Instant::now();
        if let Err(error) = request.validate() {
            return Ok(JavaInteractionMapEngineOutput {
                result: JavaInteractionMapResult::invalid_request(request, format!("{error:#}")),
                telemetry: self.empty_telemetry(started),
            });
        }
        let definition_request = request.as_definition_request()?;
        if let Some(rejection) = self.request_rejection(&definition_request)? {
            let message = rejection
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            let result = match rejection.outcome {
                DefinitionAtPositionOutcome::StaleDocument => {
                    JavaInteractionMapResult::stale_document(request, message)
                }
                DefinitionAtPositionOutcome::Unavailable => {
                    JavaInteractionMapResult::unavailable(request, message)
                }
                _ => JavaInteractionMapResult::invalid_request(request, message),
            };
            return Ok(JavaInteractionMapEngineOutput {
                result,
                telemetry: self.empty_telemetry(started),
            });
        }
        cancellation_token.bail_if_cancelled()?;
        self.prepare_workspace_generation(request.workspace.workspace_generation)?;
        let before_cache = self.cache_snapshot();
        let (before_resolution_hits, before_resolution_misses) = self.resolution_cache_counts();
        let source_snapshot =
            self.collect_source_snapshot(&definition_request, cancellation_token)?;
        let source_snapshot_micros = source_snapshot.source_snapshot_micros;
        let AcquiredResolutionSurface {
            surface,
            fact_parse_micros,
            link_micros,
            reparsed_files,
            ..
        } = self.acquire_resolution_surface(
            request.workspace.workspace_generation,
            &source_snapshot,
            cancellation_token,
        )?;
        let (semantic_generation, semantic_fingerprint) =
            java_interaction_semantic_identity(request, &surface);
        let lookup_started = Instant::now();
        let result = if request
            .known_semantic_fingerprint
            .as_deref()
            .is_some_and(|known| known == semantic_fingerprint)
        {
            JavaInteractionMapResult::not_modified(
                request,
                semantic_generation,
                semantic_fingerprint,
            )
        } else {
            let target = self.resolve_request_document(&definition_request)?;
            let resolved = surface.resolve_interaction_document(&target, &definition_request)?;
            cancellation_token.bail_if_cancelled()?;
            let inventory = self.interaction_file_inventory(&source_snapshot, &surface);
            build_java_interaction_map(
                request,
                &resolved,
                &surface,
                &self.workspace,
                &self.dependency_source_roots,
                inventory,
                semantic_generation,
                semantic_fingerprint,
            )?
        };
        let lookup_micros = duration_micros(lookup_started.elapsed());
        cancellation_token.bail_if_cancelled()?;
        let after_cache = self.cache_snapshot();
        let (after_resolution_hits, after_resolution_misses) = self.resolution_cache_counts();
        let resolution_cache_entries = self
            .resolution_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entries
            .len()
            .try_into()
            .unwrap_or(u64::MAX);
        let (resolution_types, resolution_fields, resolution_methods) =
            surface.declaration_counts();
        Ok(JavaInteractionMapEngineOutput {
            result,
            telemetry: DefinitionAtPositionEngineTelemetry {
                source_snapshot_micros,
                fact_parse_micros,
                link_micros,
                lookup_micros,
                total_micros: duration_micros(started.elapsed()),
                fact_cache_hits: after_cache.hits.saturating_sub(before_cache.hits),
                fact_cache_misses: after_cache.misses.saturating_sub(before_cache.misses),
                resolution_cache_hits: after_resolution_hits.saturating_sub(before_resolution_hits),
                resolution_cache_misses: after_resolution_misses
                    .saturating_sub(before_resolution_misses),
                resolution_cache_entries,
                resolution_declarations: surface.declaration_count().try_into().unwrap_or(u64::MAX),
                resolution_types: resolution_types.try_into().unwrap_or(u64::MAX),
                resolution_fields: resolution_fields.try_into().unwrap_or(u64::MAX),
                resolution_methods: resolution_methods.try_into().unwrap_or(u64::MAX),
                usage_index_build_micros: 0,
                usage_index_cache_hits: 0,
                usage_index_candidate_files: 0,
                usage_index_parsed_files: 0,
                usage_index_retained_rows: 0,
                usage_index_cache_entries: 0,
                usage_index_cache_retained_bytes: 0,
                usage_index_cache_evictions: 0,
                reparsed_files,
                source_files: self.workspace.files.len().try_into().unwrap_or(u64::MAX),
                cache: after_cache,
            },
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the inventory exhaustively records workspace, JDK, dependency, and missing-root terminal states in one ordered ledger"
    )]
    fn interaction_file_inventory(
        &self,
        snapshot: &DefinitionSourceSnapshot,
        surface: &JavaDefinitionResolutionSurface,
    ) -> Vec<JavaInteractionFileOutput> {
        let mut files = BTreeMap::<(String, String, String), JavaInteractionFileOutput>::new();
        for ((file, source), key) in snapshot
            .files
            .iter()
            .zip(&snapshot.sources)
            .zip(&snapshot.keys)
        {
            if !self.workspace.files.iter().any(|candidate| {
                candidate.root_id == file.root_id
                    && candidate.root_relative_path == file.root_relative_path
            }) {
                continue;
            }
            let state = if key.content_hash == blake3_content_hash(source) {
                JavaInteractionFileState::Covered
            } else {
                JavaInteractionFileState::Stale
            };
            files.insert(
                (
                    file.report_path.clone(),
                    file.source_set.clone(),
                    key.content_hash.clone(),
                ),
                JavaInteractionFileOutput {
                    address: contributed_address(
                        "workspace",
                        &file.root_id,
                        &file.root_relative_path,
                    ),
                    resolver_id: "workspace".to_owned(),
                    root_id: file.root_id.clone(),
                    root_relative_path: file.root_relative_path.clone(),
                    report_path: file.report_path.clone(),
                    source_set: file.source_set.clone(),
                    content_hash: Some(key.content_hash.clone()),
                    state,
                    diagnostic: None,
                },
            );
        }

        for fact in surface.files() {
            let key = (
                fact.report_path.clone(),
                fact.source_set.clone(),
                fact.source_hash.clone(),
            );
            if files.contains_key(&key) {
                continue;
            }
            let jdk_identity = self
                .workspace
                .jdk_sources
                .report_identity(&fact.report_path, &fact.source_set);
            let dependency_identity =
                self.dependency_source_identity(&fact.report_path, &fact.source_set);
            let (address, resolver_id, root_id, root_relative_path, state, diagnostic) =
                if let Some(identity) = jdk_identity {
                    (
                        contributed_address(
                            "jdk-source",
                            &identity.root_id,
                            &identity.root_relative_path,
                        ),
                        "jdk-source".to_owned(),
                        identity.root_id,
                        identity.root_relative_path,
                        JavaInteractionFileState::Covered,
                        None,
                    )
                } else if let Some((root, relative)) = dependency_identity {
                    (
                        contributed_address("dependency-source", &root.root_id, &relative),
                        "dependency-source".to_owned(),
                        root.root_id.clone(),
                        relative,
                        JavaInteractionFileState::Covered,
                        None,
                    )
                } else {
                    (
                        contributed_address("dependency-index", "jdk", &fact.report_path),
                        "dependency-index".to_owned(),
                        "jdk".to_owned(),
                        fact.report_path.clone(),
                        JavaInteractionFileState::Partial,
                        Some(
                            "JDK semantic facts were indexed, but their exact source identity was not available"
                                .to_owned(),
                        ),
                    )
                };
            files.insert(
                key,
                JavaInteractionFileOutput {
                    address,
                    resolver_id,
                    root_id,
                    root_relative_path,
                    report_path: fact.report_path.clone(),
                    source_set: fact.source_set.clone(),
                    content_hash: Some(fact.source_hash.clone()),
                    state,
                    diagnostic,
                },
            );
        }

        if let Some(dependencies) = &self.dependencies {
            for span in dependencies
                .definitions
                .iter()
                .flat_map(|definition| [&definition.identifier_span, &definition.declaration_span])
                .chain(dependencies.usages.iter().map(|usage| &usage.span))
                .chain(
                    dependencies
                        .diagnostics
                        .iter()
                        .filter_map(|diagnostic| diagnostic.span.as_ref()),
                )
            {
                let key = (
                    span.path.clone(),
                    span.source_set.clone(),
                    span.source_hash.clone(),
                );
                files
                    .entry(key)
                    .or_insert_with(|| self.dependency_inventory_file(span));
            }
        }

        for root in self
            .workspace
            .context
            .source_roots
            .iter()
            .filter(|root| !root.exists)
        {
            files.insert(
                (root.path.clone(), root.source_set.clone(), String::new()),
                JavaInteractionFileOutput {
                    address: root.path.clone(),
                    resolver_id: "unavailable-source-root".to_owned(),
                    root_id: root.id.clone(),
                    root_relative_path: root.path.clone(),
                    report_path: root.path.clone(),
                    source_set: root.source_set.clone(),
                    content_hash: None,
                    state: JavaInteractionFileState::Missing,
                    diagnostic: Some("Selected Java source root is unavailable".to_owned()),
                },
            );
        }
        files.into_values().collect()
    }

    fn dependency_inventory_file(&self, span: &JavaSourceSpanOutput) -> JavaInteractionFileOutput {
        if let Some((root, relative)) =
            self.dependency_source_identity(&span.path, &span.source_set)
        {
            return JavaInteractionFileOutput {
                address: contributed_address("dependency-source", &root.root_id, &relative),
                resolver_id: "dependency-source".to_owned(),
                root_id: root.root_id.clone(),
                root_relative_path: relative,
                report_path: span.path.clone(),
                source_set: span.source_set.clone(),
                content_hash: Some(span.source_hash.clone()),
                state: JavaInteractionFileState::Covered,
                diagnostic: None,
            };
        }
        JavaInteractionFileOutput {
            address: contributed_address("dependency-index", "dependency-index", &span.path),
            resolver_id: "dependency-index".to_owned(),
            root_id: "dependency-index".to_owned(),
            root_relative_path: span.path.clone(),
            report_path: span.path.clone(),
            source_set: span.source_set.clone(),
            content_hash: Some(span.source_hash.clone()),
            state: JavaInteractionFileState::Covered,
            diagnostic: Some(
                "Indexed dependency semantics are available; exact source material is not acquired"
                    .to_owned(),
            ),
        }
    }

    fn dependency_source_identity(
        &self,
        report_path: &str,
        source_set: &str,
    ) -> Option<(&DefinitionDependencySourceRoot, String)> {
        self.dependency_source_roots.iter().find_map(|root| {
            if root.source_set != source_set {
                return None;
            }
            let relative = report_path
                .strip_prefix(root.report_prefix.trim_end_matches('/'))?
                .strip_prefix('/')?;
            (!relative.is_empty() && !relative.split('/').any(str::is_empty))
                .then(|| (root, relative.to_owned()))
        })
    }

    fn usage_request_rejection(
        &self,
        request: &UsageAtPositionRequest,
    ) -> EyreResult<Option<UsageAtPositionResult>> {
        let definition_request = request.as_definition_request();
        if let Err(error) = request.validate() {
            return Ok(Some(UsageAtPositionResult::from_definition(
                DefinitionAtPositionResult::invalid_request(
                    &definition_request,
                    self.workspace.context.clone(),
                    format!("{error:#}"),
                ),
            )));
        }
        Ok(self
            .request_rejection(&definition_request)?
            .map(UsageAtPositionResult::from_definition))
    }

    fn request_rejection(
        &self,
        request: &DefinitionAtPositionRequest,
    ) -> EyreResult<Option<DefinitionAtPositionResult>> {
        if let Err(error) = validate_definition_request_workspace_identity(&self.workspace, request)
        {
            return Ok(Some(DefinitionAtPositionResult::invalid_request(
                request,
                self.workspace.context.clone(),
                format!("{error:#}"),
            )));
        }
        let dependency_identity = self
            .dependency_index
            .as_ref()
            .map(|index| index.expected_identity.as_str());
        if request.workspace.dependency_index_identity.as_deref() != dependency_identity {
            return Ok(Some(DefinitionAtPositionResult::invalid_request(
                request,
                self.workspace.context.clone(),
                "definition request dependency-index identity does not match the engine",
            )));
        }
        let target = match self.resolve_request_document(request) {
            Ok(target) => target,
            Err(error) => {
                return Ok(Some(DefinitionAtPositionResult::invalid_request(
                    request,
                    self.workspace.context.clone(),
                    format!("{error:#}"),
                )));
            }
        };
        let Some(expected_disk_hash) = request.document.disk_content_hash.as_deref() else {
            return Ok(None);
        };
        let Ok(disk_source) = fs::read_to_string(&target.absolute_path) else {
            return Ok(Some(DefinitionAtPositionResult::stale_document(
                request,
                self.workspace.context.clone(),
                "Could not verify the captured document against its current disk contents",
            )));
        };
        let current_disk_hash =
            content_hash_with_expected_algorithm(&disk_source, expected_disk_hash)?;
        Ok((current_disk_hash != expected_disk_hash).then(|| {
            DefinitionAtPositionResult::stale_document(
                request,
                self.workspace.context.clone(),
                "The document changed on disk after the editor snapshot was captured",
            )
        }))
    }

    fn collect_source_snapshot(
        &self,
        request: &DefinitionAtPositionRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<DefinitionSourceSnapshot> {
        let snapshot_started = Instant::now();
        let mut files = self.workspace.files.clone();
        let target = self.resolve_request_document(request)?;
        if !files.iter().any(|file| {
            file.root_id == target.root_id && file.root_relative_path == target.root_relative_path
        }) {
            files.push(target);
        }
        files.sort_by(|left, right| {
            (&left.report_path, &left.source_set, &left.absolute_path).cmp(&(
                &right.report_path,
                &right.source_set,
                &right.absolute_path,
            ))
        });
        let snapshots = files
            .par_iter()
            .enumerate()
            .map(|(sequence, file)| {
                cancellation_token.bail_if_cancelled()?;
                let source = Self::source_for_request(file, request)?;
                let key = Self::fact_cache_key(request, file, sequence, &source);
                Ok((source, key))
            })
            .collect::<EyreResult<Vec<_>>>()?;
        let (sources, keys) = snapshots.into_iter().unzip();
        Ok(DefinitionSourceSnapshot {
            files,
            sources,
            keys,
            source_snapshot_micros: duration_micros(snapshot_started.elapsed()),
        })
    }

    fn collect_facts(
        &self,
        snapshot: &DefinitionSourceSnapshot,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<DefinitionFactSnapshot> {
        let mut facts = Vec::with_capacity(snapshot.files.len());
        let mut fact_parse_micros = 0_u64;
        let mut reparsed_files = 0_u64;
        for ((file, source), key) in snapshot
            .files
            .iter()
            .zip(&snapshot.sources)
            .zip(&snapshot.keys)
        {
            cancellation_token.bail_if_cancelled()?;
            if let Some(cached) = self
                .cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(key)
            {
                facts.push(cached);
                continue;
            }
            let parse_started = Instant::now();
            let source_len = source.len();
            let parsed = self.parse_fact(file, source.clone(), key.sequence)?;
            fact_parse_micros =
                fact_parse_micros.saturating_add(duration_micros(parse_started.elapsed()));
            reparsed_files = reparsed_files.saturating_add(1);
            let retained_bytes = source_len
                .saturating_add(facet_json::to_string(&parsed).map_or(0, |encoded| encoded.len()));
            self.cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key.clone(), parsed.clone(), retained_bytes, self.limits);
            facts.push(parsed);
        }
        Ok(DefinitionFactSnapshot {
            facts,
            fact_parse_micros,
            reparsed_files,
        })
    }

    fn fact_cache_key(
        request: &DefinitionAtPositionRequest,
        file: &JavaSourceFile,
        sequence: usize,
        source: &str,
    ) -> FactCacheKey {
        FactCacheKey {
            workspace_generation: request.workspace.workspace_generation,
            sequence: sequence.try_into().unwrap_or(u64::MAX),
            root_id: file.root_id.clone(),
            root_relative_path: file.root_relative_path.clone(),
            report_path: file.report_path.clone(),
            source_set: file.source_set.clone(),
            content_hash: blake3_content_hash(source),
        }
    }

    fn parse_fact(
        &self,
        file: &JavaSourceFile,
        source: String,
        sequence: u64,
    ) -> EyreResult<JavaFileFacts> {
        let visible_source_sets = self.visible_source_sets(&file.source_set);
        extract_java_file_facts_from_text_with_detail(
            JavaFileFactsInput {
                sequence,
                report_path: &file.report_path,
                source_set: &file.source_set,
                visible_source_sets: &visible_source_sets,
            },
            source,
            None,
            JavaFileFactDetail::Declarations,
        )
    }

    fn link_facts(
        &self,
        mut facts: Vec<JavaFileFacts>,
        source_files: usize,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<(JavaLiveDefinitionSurface, u64)> {
        cancellation_token.bail_if_cancelled()?;
        let started = Instant::now();
        let first_jdk_sequence = u64::try_from(facts.len()).unwrap_or(u64::MAX);
        let visible_source_sets = self
            .workspace
            .context
            .source_sets
            .iter()
            .map(|source_set| source_set.id.clone())
            .collect::<Vec<_>>();
        let mut jdk_facts = self.workspace.jdk_sources.facts_for_project(
            &facts,
            first_jdk_sequence,
            &visible_source_sets,
            cancellation_token,
        )?;
        let mut external_resolution = self.external_resolution.clone();
        external_resolution.extend(jdk_resolution_definitions(&jdk_facts));
        external_resolution.sort();
        external_resolution.dedup();
        facts.append(&mut jdk_facts);
        let expected_files = facts.len();
        let mut linker =
            JavaDefinitionLinker::new(self.workspace.context.clone(), &external_resolution);
        for file_facts in facts {
            cancellation_token.bail_if_cancelled()?;
            linker.ingest(file_facts)?;
        }
        let mut live = linker.seal_surface(expected_files)?;
        live.diagnostics
            .extend(self.workspace.diagnostics.iter().cloned());
        live.diagnostics.sort();
        live.diagnostics.dedup();
        debug_assert!(expected_files >= source_files);
        Ok((live, duration_micros(started.elapsed())))
    }

    fn lookup(
        &self,
        request: &DefinitionAtPositionRequest,
        surface: &Arc<JavaDefinitionResolutionSurface>,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<(DefinitionAtPositionResult, u64)> {
        cancellation_token.bail_if_cancelled()?;
        let started = Instant::now();
        let target = self.resolve_request_document(request)?;
        let mut result = surface.definition_at_position(&self.workspace, &target, request)?;
        normalize_definition_at_position_context(
            self.workspace.context.clone(),
            self.dependencies.as_ref(),
            &mut result,
        );
        if let Some(dependency_index) = &self.dependency_index {
            result = result.with_dependency_index(dependency_index.clone());
        }
        self.enrich_dependency_source_spans(&mut result);
        self.enrich_jdk_source_spans(&mut result);
        cancellation_token.bail_if_cancelled()?;
        Ok((result, duration_micros(started.elapsed())))
    }

    fn lookup_usages(
        &self,
        request: &UsageAtPositionRequest,
        surface: &Arc<JavaDefinitionResolutionSurface>,
        usage_surface: &JavaUsageResolutionSurface,
        source_snapshot: &DefinitionSourceSnapshot,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<(UsageAtPositionResult, u64, JavaUsageResolutionTelemetry)> {
        cancellation_token.bail_if_cancelled()?;
        let started = Instant::now();
        let definition_request = request.as_definition_request();
        let target = self.resolve_request_document(&definition_request)?;
        let (mut result, usage_telemetry) = surface.usages_at_position(
            usage_surface,
            &self.workspace,
            &target,
            JavaUsageSourceSnapshot {
                files: &source_snapshot.files,
                sources: &source_snapshot.sources,
                dependencies: self.dependencies.as_ref(),
            },
            request,
            cancellation_token,
        )?;
        normalize_usage_at_position_context(
            self.workspace.context.clone(),
            self.dependencies.as_ref(),
            &mut result,
        );
        if let Some(dependency_index) = &self.dependency_index {
            result = result.with_dependency_index(dependency_index.clone());
        }
        self.enrich_usage_dependency_source_spans(&mut result);
        self.enrich_usage_jdk_source_spans(&mut result);
        result.apply_result_limits(
            USAGE_AT_POSITION_MAX_RESULTS,
            USAGE_AT_POSITION_MAX_ENCODED_BYTES,
            usage_telemetry.discarded_candidates,
        )?;
        result.refresh_index_fingerprint();
        cancellation_token.bail_if_cancelled()?;
        Ok((result, duration_micros(started.elapsed()), usage_telemetry))
    }

    fn enrich_dependency_source_spans(&self, result: &mut DefinitionAtPositionResult) {
        for definition in &mut result.definitions {
            self.enrich_dependency_source_span(&mut definition.identifier_span);
            self.enrich_dependency_source_span(&mut definition.declaration_span);
        }
    }

    fn enrich_jdk_source_spans(&self, result: &mut DefinitionAtPositionResult) {
        for definition in &mut result.definitions {
            self.workspace
                .jdk_sources
                .enrich_span(&mut definition.identifier_span);
            self.workspace
                .jdk_sources
                .enrich_span(&mut definition.declaration_span);
        }
    }

    fn enrich_usage_dependency_source_spans(&self, result: &mut UsageAtPositionResult) {
        for definition in &mut result.definitions {
            self.enrich_dependency_source_span(&mut definition.identifier_span);
            self.enrich_dependency_source_span(&mut definition.declaration_span);
        }
        for usage in &mut result.usages {
            self.enrich_dependency_source_span(&mut usage.span);
        }
    }

    fn enrich_usage_jdk_source_spans(&self, result: &mut UsageAtPositionResult) {
        for definition in &mut result.definitions {
            self.workspace
                .jdk_sources
                .enrich_span(&mut definition.identifier_span);
            self.workspace
                .jdk_sources
                .enrich_span(&mut definition.declaration_span);
        }
        for usage in &mut result.usages {
            self.workspace.jdk_sources.enrich_span(&mut usage.span);
        }
    }

    fn enrich_dependency_source_span(&self, span: &mut DefinitionSourceSpanOutput) {
        if span.resolver_id != "dependency-index" {
            return;
        }
        let mut matches = Vec::new();
        for root in &self.dependency_source_roots {
            if root.source_set != span.source_set {
                continue;
            }
            let prefix = root.report_prefix.trim_end_matches('/');
            let Some(relative) = span
                .report_path
                .strip_prefix(prefix)
                .and_then(|tail| tail.strip_prefix('/'))
            else {
                continue;
            };
            if relative.is_empty() || relative.split('/').any(str::is_empty) {
                continue;
            }
            let mut native = root.canonical_absolute_path.clone();
            for segment in relative.split('/') {
                native.push(segment);
            }
            let Ok(source) = fs::read_to_string(&native) else {
                continue;
            };
            if blake3_content_hash(&source) != span.source_hash {
                continue;
            }
            let Ok(start) = usize::try_from(span.start_byte) else {
                continue;
            };
            let Ok(end) = usize::try_from(span.end_byte) else {
                continue;
            };
            if end > source.len()
                || start > end
                || !source.is_char_boundary(start)
                || !source.is_char_boundary(end)
            {
                continue;
            }
            matches.push((root, relative.to_owned(), source));
        }
        let [(root, relative, source)] = matches.as_slice() else {
            return;
        };
        "dependency-source".clone_into(&mut span.resolver_id);
        span.root_id.clone_from(&root.root_id);
        span.root_relative_path.clone_from(relative);
        span.address = contributed_address("dependency-source", &root.root_id, relative);
        span.source_sha256 = Some(sha256_content_hash(source));
    }

    /// Analyze one request without exposing transport-independent telemetry.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::analyze_with_telemetry`].
    pub fn analyze(
        &self,
        request: &DefinitionAtPositionRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<DefinitionAtPositionResult> {
        self.analyze_with_telemetry(request, cancellation_token)
            .map(|output| output.result)
    }

    /// Analyze one usage request without returning transport telemetry.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::analyze_usages_with_telemetry`].
    pub fn analyze_usages(
        &self,
        request: &UsageAtPositionRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<UsageAtPositionResult> {
        self.analyze_usages_with_telemetry(request, cancellation_token)
            .map(|output| output.result)
    }

    /// Analyze one interaction-map request without transport telemetry.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::analyze_interaction_map_with_telemetry`].
    pub fn analyze_interaction_map(
        &self,
        request: &JavaInteractionMapRequest,
        cancellation_token: &CancellationToken,
    ) -> EyreResult<JavaInteractionMapResult> {
        self.analyze_interaction_map_with_telemetry(request, cancellation_token)
            .map(|output| output.result)
    }

    fn visible_source_sets(&self, source_set: &str) -> Vec<String> {
        let mut visible = self
            .workspace
            .context
            .source_sets
            .iter()
            .find(|candidate| candidate.id == source_set)
            .map_or_else(Vec::new, |candidate| candidate.visible_source_sets.clone());
        visible.push(source_set.to_owned());
        visible.sort();
        visible.dedup();
        visible
    }

    fn source_for_request(
        file: &JavaSourceFile,
        request: &DefinitionAtPositionRequest,
    ) -> EyreResult<String> {
        if file.root_id == request.document.root_id
            && file.root_relative_path == request.document.root_relative_path
        {
            return Ok(request.document.text.clone());
        }
        if let Some(source) = &file.source_override {
            return Ok(source.clone());
        }
        fs::read_to_string(&file.absolute_path).map_err(|error| {
            eyre!(
                "failed to read Java source `{}` for definition analysis: {error}",
                file.report_path
            )
        })
    }

    fn resolve_request_document(
        &self,
        request: &DefinitionAtPositionRequest,
    ) -> EyreResult<JavaSourceFile> {
        let workspace_matches = self
            .workspace
            .files
            .iter()
            .filter(|file| {
                file.root_id == request.document.root_id
                    && file.root_relative_path == request.document.root_relative_path
            })
            .collect::<Vec<_>>();
        match workspace_matches.as_slice() {
            [file] => {
                validate_definition_document_projection(file, request, "workspace")?;
                return Ok((*file).clone());
            }
            [] => {}
            matches => {
                bail!(
                    "definition document `{}`:`{}` matched {} editable workspace files",
                    request.document.root_id,
                    request.document.root_relative_path,
                    matches.len()
                );
            }
        }

        if let Some(file) = self.workspace.jdk_sources.addressed_source_file(
            &request.document.root_id,
            &request.document.root_relative_path,
        )? {
            validate_definition_document_projection(&file, request, "jdk-source")?;
            return Ok(file);
        }

        self.resolve_dependency_request_document(request)
    }

    fn resolve_dependency_request_document(
        &self,
        request: &DefinitionAtPositionRequest,
    ) -> EyreResult<JavaSourceFile> {
        let dependency_roots = self
            .dependency_source_roots
            .iter()
            .filter(|root| root.root_id == request.document.root_id)
            .collect::<Vec<_>>();
        let root = match dependency_roots.as_slice() {
            [root] => *root,
            [] => {
                bail!(
                    "definition document `{}`:`{}` has no editable, managed-JDK, or acquired-dependency source authority",
                    request.document.root_id,
                    request.document.root_relative_path
                );
            }
            roots => {
                bail!(
                    "definition document root `{}` matched {} acquired dependency source authorities",
                    request.document.root_id,
                    roots.len()
                );
            }
        };
        if request.document.root_relative_path.is_empty()
            || request.document.root_relative_path.contains('\\')
            || request
                .document
                .root_relative_path
                .split('/')
                .any(|segment| segment.is_empty() || matches!(segment, "." | ".."))
        {
            bail!("addressed dependency-source path is not canonical");
        }
        // Keep the root and child in the same canonical Windows namespace.
        // `dunce::canonicalize` intentionally removes the verbatim `\\?\`
        // prefix when a path is short enough, but retains it for paths beyond
        // MAX_PATH. Comparing such mixed spellings made a legitimate long
        // dependency document appear to escape its own root.
        let canonical_root = fs::canonicalize(&root.canonical_absolute_path).map_err(|error| {
            eyre!(
                "failed to resolve acquired dependency source authority `{}`: {error}",
                root.root_id
            )
        })?;
        let candidate = canonical_root.join(&request.document.root_relative_path);
        let absolute_path = fs::canonicalize(&candidate).map_err(|error| {
            eyre!(
                "failed to resolve addressed dependency source `{}`:`{}`: {error}",
                request.document.root_id,
                request.document.root_relative_path
            )
        })?;
        if !absolute_path.starts_with(&canonical_root) {
            bail!(
                "addressed dependency source `{}`:`{}` escapes its canonical root",
                request.document.root_id,
                request.document.root_relative_path
            );
        }
        if !absolute_path.is_file()
            || absolute_path
                .extension()
                .and_then(|extension| extension.to_str())
                != Some("java")
        {
            bail!(
                "addressed dependency source `{}`:`{}` is not a Java file",
                request.document.root_id,
                request.document.root_relative_path
            );
        }
        let file = JavaSourceFile {
            absolute_path,
            root_id: root.root_id.clone(),
            root_relative_path: request.document.root_relative_path.clone(),
            report_path: format!(
                "{}/{}",
                root.report_prefix.trim_end_matches('/'),
                request.document.root_relative_path
            ),
            source_set: root.source_set.clone(),
            source_override: None,
        };
        validate_definition_document_projection(&file, request, "dependency-source")?;
        Ok(file)
    }

    fn empty_telemetry(&self, started: Instant) -> DefinitionAtPositionEngineTelemetry {
        DefinitionAtPositionEngineTelemetry {
            source_snapshot_micros: 0,
            fact_parse_micros: 0,
            link_micros: 0,
            lookup_micros: 0,
            total_micros: duration_micros(started.elapsed()),
            fact_cache_hits: 0,
            fact_cache_misses: 0,
            resolution_cache_hits: 0,
            resolution_cache_misses: 0,
            resolution_cache_entries: self
                .resolution_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entries
                .len()
                .try_into()
                .unwrap_or(u64::MAX),
            resolution_declarations: 0,
            resolution_types: 0,
            resolution_fields: 0,
            resolution_methods: 0,
            usage_index_build_micros: 0,
            usage_index_cache_hits: 0,
            usage_index_candidate_files: 0,
            usage_index_parsed_files: 0,
            usage_index_retained_rows: 0,
            usage_index_cache_entries: 0,
            usage_index_cache_retained_bytes: 0,
            usage_index_cache_evictions: 0,
            reparsed_files: 0,
            source_files: self.workspace.files.len().try_into().unwrap_or(u64::MAX),
            cache: self.cache_snapshot(),
        }
    }
}

fn duration_micros(duration: Duration) -> u64 {
    duration.as_micros().try_into().unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "definition_at_position_engine_tests.rs"]
mod tests;
