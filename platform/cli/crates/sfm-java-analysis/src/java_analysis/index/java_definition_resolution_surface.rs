use super::JavaLiveDefinitionSurface;
use super::JavaResolvedInteractionDocument;
use super::JavaUsageResolutionSurface;
use super::JavaUsageResolutionTelemetry;
use super::JavaUsageSourceSnapshot;
use super::append_dependency_declarations::append_dependency_members;
use super::append_dependency_declarations::append_dependency_types;
use super::append_live_declarations::append_live_members;
use super::append_live_declarations::append_live_types;
use super::collect_file_usages::collect_file_usages;
use super::declaration_usages::declaration_usages_for_files;
use super::definition_at_position_from_parts::definition_at_position_from_parts;
use super::dependency_source_sets::add_dependency_source_sets;
use super::field_declaration::FieldDeclaration;
use super::java_index_model::JavaIndexModel;
use super::method_declaration::MethodDeclaration;
use super::snapshot_definition_span_resolver::SnapshotDefinitionSpanResolver;
use super::type_declaration::TypeDeclaration;
use super::type_lookup::TypeLookup;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionAtPositionResult;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaFileFactIdentity;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::JavaUsageKind;
use crate::java_analysis::UsageAtPositionOutcome;
use crate::java_analysis::UsageAtPositionRequest;
use crate::java_analysis::UsageAtPositionResult;
use crate::java_analysis::UsageAtPositionUsageOutput;
use crate::java_analysis::syntax::JAVA_PARSER_FINGERPRINT;
use crate::java_analysis::syntax::JavaSyntaxFile;
use eyre::Result;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Immutable name/member lookup surface shared by many editor-location queries.
///
/// Building these sorted declaration vectors and lookup maps dominates a fresh
/// location query. The symbol server therefore constructs one surface from a
/// linked fact snapshot and reuses it while that exact workspace/content
/// identity remains current. Request-local syntax trees never enter this value.
#[derive(Clone, Debug)]
pub(crate) struct JavaDefinitionResolutionSurface {
    pub(super) context: JavaAnalysisContextOutput,
    pub(super) files: Vec<JavaFileFactIdentity>,
    pub(super) types: Vec<TypeDeclaration>,
    pub(super) fields: Vec<FieldDeclaration>,
    pub(super) methods: Vec<MethodDeclaration>,
    pub(super) type_lookup: TypeLookup,
    pub(super) field_lookup: BTreeMap<(String, String), Vec<usize>>,
    pub(super) method_lookup: BTreeMap<(String, String), Vec<usize>>,
    pub(super) diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
}

impl JavaDefinitionResolutionSurface {
    /// Build the immutable declaration/lookup state used by request-local
    /// syntax walks. This is intentionally separate from `JavaSymbolIndex`:
    /// editor queries need the global resolution vocabulary, but they do not
    /// need to clone/sort every global usage and definition for each cursor.
    pub(crate) fn build(
        workspace: &JavaSourceWorkspace,
        live: &JavaLiveDefinitionSurface,
        dependencies: Option<&DependencyJavaSymbolIndexBody>,
    ) -> Arc<Self> {
        let mut context = workspace.context.clone();
        JAVA_PARSER_FINGERPRINT.clone_into(&mut context.parser_fingerprint);
        if let Some(dependencies) = dependencies {
            add_dependency_source_sets(&mut context, dependencies);
        }

        // Build lookup visibility from the normalized context, not the
        // original workspace. `add_dependency_source_sets` teaches that
        // context both directions which are absent from an editable-workspace
        // snapshot: live sources may see indexed dependencies, and acquired
        // dependency documents may see the managed JDK. Reconstructing this
        // relation from `workspace.is_visible` silently discarded the latter
        // edge and made imports such as `java.util.function.Supplier`
        // inaccessible only after navigation entered dependency source.
        let visibility = context
            .source_sets
            .iter()
            .flat_map(|source_set| {
                source_set
                    .visible_source_sets
                    .iter()
                    .map(|target| (source_set.id.clone(), target.clone()))
            })
            .collect::<BTreeSet<_>>();

        let mut diagnostics = live.diagnostics.clone();
        let mut types = Vec::new();
        append_live_types(live, &mut types);
        if let Some(dependencies) = dependencies {
            diagnostics.extend(dependencies.diagnostics.iter().cloned());
            append_dependency_types(dependencies, &mut types);
        }
        let type_lookup = TypeLookup::new(&types, visibility);

        let mut fields = Vec::new();
        let mut methods = Vec::new();
        append_live_members(live, &mut fields, &mut methods);
        if let Some(dependencies) = dependencies {
            append_dependency_members(dependencies, &mut fields, &mut methods);
        }
        diagnostics.sort();
        diagnostics.dedup();
        let field_lookup = member_lookup(fields.iter().map(FieldDeclaration::symbol));
        let method_lookup = member_lookup(methods.iter().map(MethodDeclaration::symbol));

        Arc::new(Self {
            context,
            files: live.files.clone(),
            types,
            fields,
            methods,
            type_lookup,
            field_lookup,
            method_lookup,
            diagnostics,
        })
    }

    /// Parse and walk only the addressed current document against this warm
    /// global resolution surface.
    pub(crate) fn definition_at_position(
        self: &Arc<Self>,
        workspace: &JavaSourceWorkspace,
        target: &JavaSourceFile,
        request: &DefinitionAtPositionRequest,
    ) -> Result<DefinitionAtPositionResult> {
        let resolved = self.resolve_interaction_document(target, request)?;
        Ok(definition_at_position_from_parts(
            self.context.clone(),
            |selected_symbols| {
                let mut definitions = self.definitions_for_symbols(selected_symbols);
                definitions.extend(
                    resolved
                        .local_definitions
                        .iter()
                        .filter(|definition| selected_symbols.contains(&definition.symbol))
                        .cloned(),
                );
                definitions
            },
            &resolved.usages,
            self.diagnostics.iter().chain(resolved.diagnostics.iter()),
            request,
            workspace,
        ))
    }

    /// Parse and semantically resolve an addressed document exactly once.
    ///
    /// The returned syntax tree remains request-owned. It is deliberately not
    /// admitted to the workspace cache: its identity is the caller supplied
    /// content hash and request generation, and stale consumers must discard
    /// the complete interaction map.
    pub(crate) fn resolve_interaction_document(
        self: &Arc<Self>,
        target: &JavaSourceFile,
        request: &DefinitionAtPositionRequest,
    ) -> Result<JavaResolvedInteractionDocument> {
        let mut target = target.clone();
        target.source_override = Some(request.document.text.clone());
        let parsed = JavaSyntaxFile::parse_with_diagnostic_limit(&target, None)?;
        let mut diagnostics = parsed.diagnostics.clone();
        let model = JavaIndexModel {
            files: vec![parsed],
            resolution: Arc::clone(self),
        };
        let mut usages = declaration_usages_for_files(&model);
        let (mut file_usages, mut file_diagnostics, local_definitions) =
            collect_file_usages(&model, 0);
        usages.append(&mut file_usages);
        diagnostics.append(&mut file_diagnostics);
        usages.sort();
        usages.dedup();
        diagnostics.sort();
        diagnostics.dedup();

        Ok(JavaResolvedInteractionDocument {
            syntax: model
                .files
                .into_iter()
                .next()
                .ok_or_else(|| eyre!("addressed Java interaction model has no syntax document"))?,
            usages,
            local_definitions,
            diagnostics,
        })
    }

    /// Resolve only the declarations selected by the addressed document.
    ///
    /// The previous warm path streamed every declaration through
    /// `definition_at_position_from_parts`, which made every cursor query scan
    /// the complete dependency/JDK vocabulary. These lookup tables already
    /// exist for semantic linking, so reuse them as an exact identity index.
    pub(crate) fn definitions_for_symbols(
        &self,
        selected_symbols: &BTreeSet<JavaSymbolIdentityOutput>,
    ) -> Vec<JavaSymbolDefinitionOutput> {
        let mut definitions = Vec::new();
        for symbol in selected_symbols {
            let indices = match symbol.kind {
                JavaSymbolKind::Class
                | JavaSymbolKind::Interface
                | JavaSymbolKind::Enum
                | JavaSymbolKind::Record
                | JavaSymbolKind::Annotation => self
                    .type_lookup
                    .by_name
                    .get(&symbol.qualified_name)
                    .map_or_default(Vec::as_slice),
                JavaSymbolKind::Field => self
                    .field_lookup
                    .get(&(symbol.owner.clone(), symbol.name.clone()))
                    .map_or_default(Vec::as_slice),
                JavaSymbolKind::Method | JavaSymbolKind::Constructor => self
                    .method_lookup
                    .get(&(symbol.owner.clone(), symbol.name.clone()))
                    .map_or_default(Vec::as_slice),
                JavaSymbolKind::LocalVariable | JavaSymbolKind::Parameter => &[],
            };
            match symbol.kind {
                JavaSymbolKind::Class
                | JavaSymbolKind::Interface
                | JavaSymbolKind::Enum
                | JavaSymbolKind::Record
                | JavaSymbolKind::Annotation => {
                    definitions.extend(indices.iter().filter_map(|index| {
                        let declaration = &self.types[*index];
                        (declaration.symbol() == symbol)
                            .then(|| declaration.output().cloned())
                            .flatten()
                    }));
                }
                JavaSymbolKind::Field => definitions.extend(indices.iter().filter_map(|index| {
                    let declaration = &self.fields[*index];
                    (declaration.symbol() == symbol)
                        .then(|| declaration.output().cloned())
                        .flatten()
                })),
                JavaSymbolKind::Method | JavaSymbolKind::Constructor => {
                    definitions.extend(indices.iter().filter_map(|index| {
                        let declaration = &self.methods[*index];
                        (declaration.symbol() == symbol)
                            .then(|| declaration.output().cloned())
                            .flatten()
                    }));
                }
                JavaSymbolKind::LocalVariable | JavaSymbolKind::Parameter => {}
            }
        }
        definitions
    }

    /// Resolve the symbol at the addressed document location, then reuse or
    /// build its exact-target reference set from the same immutable source
    /// snapshot that keyed the linked declaration surface.
    pub(crate) fn usages_at_position(
        self: &Arc<Self>,
        usage_surface: &JavaUsageResolutionSurface,
        workspace: &JavaSourceWorkspace,
        target: &JavaSourceFile,
        snapshot: JavaUsageSourceSnapshot<'_>,
        request: &UsageAtPositionRequest,
        cancellation_token: &CancellationToken,
    ) -> Result<(UsageAtPositionResult, JavaUsageResolutionTelemetry)> {
        cancellation_token.bail_if_cancelled()?;
        let definition_request = request.as_definition_request();
        let definition = self.definition_at_position(workspace, target, &definition_request)?;
        let mut result = UsageAtPositionResult::from_definition(definition);
        let (UsageAtPositionOutcome::Success, [target]) =
            (result.outcome, result.targets.as_slice())
        else {
            result.refresh_index_fingerprint();
            return Ok((result, JavaUsageResolutionTelemetry::default()));
        };
        let selected = result.targets.iter().cloned().collect::<BTreeSet<_>>();
        let (mut scanned, mut usage_telemetry) = usage_surface.selected_or_build(
            self,
            snapshot.files,
            snapshot.sources,
            target,
            cancellation_token,
        )?;
        if let Some(dependencies) = snapshot.dependencies {
            for usage in &dependencies.usages {
                if selected.contains(&usage.target) {
                    scanned.record_usage(usage.clone());
                }
            }
        }
        cancellation_token.bail_if_cancelled()?;
        let discarded_candidate_count = scanned.discarded_candidate_count;
        usage_telemetry.discarded_candidates = discarded_candidate_count;
        let raw_usages = scanned.usages.into_iter().collect::<Vec<_>>();

        let selected_paths = raw_usages
            .iter()
            .map(|usage| usage.span.path.as_str())
            .collect::<BTreeSet<_>>();
        let mut diagnostics = result.diagnostics.clone();
        diagnostics.extend(scanned.diagnostics);
        diagnostics.retain(|diagnostic| {
            diagnostic.span.as_ref().is_some_and(|span| {
                selected_paths.contains(span.path.as_str())
                    || (span.path == request.document.report_path
                        && span.source_hash == request.document.content_hash)
            })
        });
        diagnostics.sort();
        diagnostics.dedup();
        result.diagnostics = diagnostics;
        let mut span_resolver =
            SnapshotDefinitionSpanResolver::new(workspace, snapshot.files, snapshot.sources);
        result.usages = raw_usages
            .into_iter()
            .map(|usage| UsageAtPositionUsageOutput {
                target: usage.target,
                kind: usage.kind,
                span: span_resolver.resolve(&usage.span),
                confidence: usage.confidence,
            })
            .collect();

        // A JDK declaration is part of the live resolution surface rather
        // than the dependency usage body. Ensure every successful target has
        // a declaration row even when no indexed usage supplied one.
        result
            .usages
            .extend(
                result
                    .definitions
                    .iter()
                    .map(|definition| UsageAtPositionUsageOutput {
                        target: definition.symbol.clone(),
                        kind: JavaUsageKind::Declaration,
                        span: definition.identifier_span.clone(),
                        confidence: definition.confidence,
                    }),
            );
        result.usages.sort();
        result.usages.dedup();
        cancellation_token.bail_if_cancelled()?;
        Ok((result, usage_telemetry))
    }

    #[must_use]
    pub(crate) fn declaration_count(&self) -> usize {
        self.types
            .len()
            .saturating_add(self.fields.len())
            .saturating_add(self.methods.len())
    }

    #[must_use]
    pub(crate) fn declaration_counts(&self) -> (usize, usize, usize) {
        (self.types.len(), self.fields.len(), self.methods.len())
    }

    #[must_use]
    pub(crate) const fn context(&self) -> &JavaAnalysisContextOutput {
        &self.context
    }

    #[must_use]
    pub(crate) fn files(&self) -> &[JavaFileFactIdentity] {
        &self.files
    }
}

pub(super) fn member_lookup<'a>(
    members: impl IntoIterator<Item = &'a JavaSymbolIdentityOutput>,
) -> BTreeMap<(String, String), Vec<usize>> {
    let mut lookup = BTreeMap::<(String, String), Vec<usize>>::new();
    for (index, symbol) in members.into_iter().enumerate() {
        lookup
            .entry((symbol.owner.clone(), symbol.name.clone()))
            .or_default()
            .push(index);
    }
    lookup
}
