use super::JavaDefinitionResolutionSurface;
use super::JavaDependencyResolutionDefinition;
use super::JavaLiveDefinitionSurface;
use super::append_dependency_declarations::append_dependency_members;
use super::append_dependency_declarations::append_dependency_types;
use super::append_live_declarations::append_live_members;
use super::append_live_declarations::append_live_types;
use super::append_resolution_declarations::append_resolution_members;
use super::append_resolution_declarations::append_resolution_types;
use super::collect_file_usages::collect_file_usages;
use super::collect_member_declarations::collect_member_declarations;
use super::collect_type_declarations::collect_type_declarations;
use super::declaration_usages::declaration_usages;
use super::definition_at_position_from_parts::definition_at_position_from_parts;
use super::dependency_source_sets::add_dependency_source_sets;
use super::dependency_source_sets::dependency_source_sets;
use super::dependency_source_sets::resolution_dependency_source_sets;
use super::field_declaration::FieldDeclaration;
use super::index_fingerprint::index_fingerprint;
use super::index_source_evidence::IndexSourceEvidence;
use super::java_definition_resolution_surface::member_lookup;
use super::java_index_model::JavaIndexModel;
use super::method_declaration::MethodDeclaration;
use super::symbol_query_diagnostics::relevant_diagnostics;
use super::symbol_query_diagnostics::relevant_list_diagnostics;
use super::type_declaration::TypeDeclaration;
use super::type_lookup::TypeLookup;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionAtPositionResult;
use crate::java_analysis::DependencyJavaSourceOrigin;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaFileFactIdentity;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolGlob;
use crate::java_analysis::JavaSymbolSelector;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::SymbolCommandOutcome;
use crate::java_analysis::SymbolDefinitionOutput;
use crate::java_analysis::SymbolListOutput;
use crate::java_analysis::SymbolUsageListOutput;
use crate::java_analysis::syntax::JAVA_PARSER_FINGERPRINT;
use crate::java_analysis::syntax::JavaSyntaxFile;
use eyre::Result;
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct JavaSymbolIndex {
    context: JavaAnalysisContextOutput,
    definitions: Vec<JavaSymbolDefinitionOutput>,
    location_definitions: Vec<JavaSymbolDefinitionOutput>,
    usages: Vec<JavaSymbolUsageOutput>,
    diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
}

impl JavaSymbolIndex {
    pub(crate) fn from_linked_definitions(
        mut context: JavaAnalysisContextOutput,
        files: &[JavaFileFactIdentity],
        mut definitions: Vec<JavaSymbolDefinitionOutput>,
        mut diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
    ) -> Self {
        definitions.sort();
        definitions.dedup();
        diagnostics.sort();
        diagnostics.dedup();
        JAVA_PARSER_FINGERPRINT.clone_into(&mut context.parser_fingerprint);
        let evidence = files
            .iter()
            .map(|file| IndexSourceEvidence {
                report_path: file.report_path.clone(),
                source_set: file.source_set.clone(),
                source_hash: file.source_hash.clone(),
            })
            .collect::<Vec<_>>();
        context.index_fingerprint = index_fingerprint(&evidence, &definitions, &[], &diagnostics);
        Self {
            context,
            definitions,
            location_definitions: Vec::new(),
            usages: Vec::new(),
            diagnostics,
        }
    }

    /// Build a deterministic, read-only source index for every file in the workspace.
    ///
    /// # Errors
    ///
    /// Returns an error when a source cannot be read or Arborium cannot create a parse tree.
    pub fn build(workspace: &JavaSourceWorkspace) -> Result<Self> {
        Self::build_workspace(workspace, true, None, None, None, None)
    }

    /// Build only declarations and declaration-time diagnostics. Definition
    /// queries do not need to traverse every expression in the workspace.
    ///
    /// # Errors
    ///
    /// Returns an error when a source cannot be read or parsed.
    pub fn build_definitions(workspace: &JavaSourceWorkspace) -> Result<Self> {
        Self::build_workspace(workspace, false, None, None, None, None)
    }

    /// Live-index SFM sources while allowing an immutable dependency payload
    /// to participate in type and member resolution.
    ///
    /// # Errors
    ///
    /// Returns an error when a live source cannot be read or parsed.
    pub fn build_with_dependencies(
        workspace: &JavaSourceWorkspace,
        dependencies: &DependencyJavaSymbolIndexBody,
        include_usages: bool,
    ) -> Result<Self> {
        Self::build_workspace(
            workspace,
            include_usages,
            Some(dependencies),
            None,
            None,
            None,
        )
    }

    pub(crate) fn build_dependency_worker(
        workspace: &JavaSourceWorkspace,
        resolution_dependencies: Option<&[JavaDependencyResolutionDefinition]>,
        include_usages: bool,
        diagnostic_limit: usize,
    ) -> Result<Self> {
        Self::build_workspace(
            workspace,
            include_usages,
            None,
            resolution_dependencies,
            Some(diagnostic_limit),
            None,
        )
    }

    #[must_use]
    pub fn from_sharded_query_bodies(
        mut context: JavaAnalysisContextOutput,
        mut live: DependencyJavaSymbolIndexBody,
        mut dependencies: DependencyJavaSymbolIndexBody,
    ) -> Self {
        add_dependency_source_sets(&mut context, &dependencies);
        let live_symbols = live
            .definitions
            .iter()
            .map(|definition| definition.symbol.clone())
            .collect::<BTreeSet<_>>();
        dependencies
            .definitions
            .retain(|definition| !live_symbols.contains(&definition.symbol));

        live.definitions.append(&mut dependencies.definitions);
        live.usages.append(&mut dependencies.usages);
        live.diagnostics.append(&mut dependencies.diagnostics);
        live.definitions.sort();
        live.definitions.dedup();
        live.usages.sort();
        live.usages.dedup();
        live.diagnostics.sort();
        live.diagnostics.dedup();
        context.index_fingerprint =
            index_fingerprint(&[], &live.definitions, &live.usages, &live.diagnostics);

        Self {
            context,
            definitions: live.definitions,
            location_definitions: Vec::new(),
            usages: live.usages,
            diagnostics: live.diagnostics,
        }
    }

    pub(super) fn build_workspace(
        workspace: &JavaSourceWorkspace,
        include_usages: bool,
        dependencies: Option<&DependencyJavaSymbolIndexBody>,
        resolution_dependencies: Option<&[JavaDependencyResolutionDefinition]>,
        diagnostic_limit: Option<usize>,
        live: Option<&JavaLiveDefinitionSurface>,
    ) -> Result<Self> {
        let mut files = workspace.files.iter().collect::<Vec<_>>();
        files.sort_by(|left, right| {
            (&left.report_path, &left.source_set, &left.absolute_path).cmp(&(
                &right.report_path,
                &right.source_set,
                &right.absolute_path,
            ))
        });
        let mut parsed = files
            .into_iter()
            .map(|file| JavaSyntaxFile::parse_with_diagnostic_limit(file, diagnostic_limit))
            .collect::<Result<Vec<_>>>()?;
        let mut jdk_files = workspace
            .jdk_sources
            .syntax_files_for_project(&parsed, &CancellationToken::new())?;
        parsed.append(&mut jdk_files);

        let source_sets = parsed
            .iter()
            .map(|file| file.source_set.clone())
            .collect::<BTreeSet<_>>();
        let mut visibility = BTreeSet::new();
        for from in &source_sets {
            for to in &source_sets {
                if workspace.is_visible(from, to) {
                    visibility.insert((from.clone(), to.clone()));
                }
            }
        }
        let mut dependency_sets = dependencies.map_or_else(BTreeSet::new, dependency_source_sets);
        if let Some(resolution_dependencies) = resolution_dependencies {
            dependency_sets.extend(resolution_dependency_source_sets(resolution_dependencies));
        }
        if let Some(live) = live {
            dependency_sets.extend(live.source_sets());
        }
        if !dependency_sets.is_empty() {
            for from in &source_sets {
                for target in &dependency_sets {
                    visibility.insert((from.clone(), target.clone()));
                }
            }
            for from in &dependency_sets {
                for target in &dependency_sets {
                    visibility.insert((from.clone(), target.clone()));
                }
            }
        }
        Ok(Self::build_from_parsed_mode(
            workspace.context.clone(),
            parsed,
            visibility,
            include_usages,
            dependencies,
            resolution_dependencies,
            live,
        ))
    }

    #[must_use]
    pub fn definition(&self, selector: &JavaSymbolSelector) -> SymbolDefinitionOutput {
        let definitions = self
            .matching_definitions(selector)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let diagnostics = relevant_diagnostics(selector, &definitions, &[], &self.diagnostics);
        let mut context = self.context.clone();
        // A definition report fingerprint describes the canonical surface the
        // query actually exposes. Unrelated declarations and diagnostics may
        // be collected by different bounded implementations without making an
        // otherwise byte-identical definition unstable.
        context.index_fingerprint = index_fingerprint(&[], &definitions, &[], &diagnostics);
        SymbolDefinitionOutput::new(
            outcome_for_match_count(definitions.len()),
            context,
            selector.to_output(),
            definitions,
            diagnostics,
        )
    }

    #[must_use]
    pub fn list(&self, pattern: &JavaSymbolGlob) -> SymbolListOutput {
        let mut definitions = self
            .definitions
            .iter()
            .filter(|definition| pattern.matches(&definition.symbol.canonical_selector()))
            .cloned()
            .collect::<Vec<_>>();
        definitions.sort_by(|left, right| {
            left.symbol
                .canonical_selector()
                .cmp(&right.symbol.canonical_selector())
                .then_with(|| left.symbol.kind.cmp(&right.symbol.kind))
                .then_with(|| {
                    left.identifier_span
                        .source_set
                        .cmp(&right.identifier_span.source_set)
                })
                .then_with(|| left.identifier_span.path.cmp(&right.identifier_span.path))
                .then_with(|| left.identifier_span.cmp(&right.identifier_span))
        });
        let diagnostics = relevant_list_diagnostics(pattern, &definitions, &self.diagnostics);
        SymbolListOutput::new(
            if definitions.is_empty() {
                SymbolCommandOutcome::NoMatch
            } else {
                SymbolCommandOutcome::Success
            },
            self.context.clone(),
            pattern.pattern().to_owned(),
            definitions,
            diagnostics,
        )
    }

    #[must_use]
    pub fn dependency_body(
        &self,
        origins: &[DependencyJavaSourceOrigin],
    ) -> DependencyJavaSymbolIndexBody {
        DependencyJavaSymbolIndexBody::new(
            self.definitions.clone(),
            self.usages.clone(),
            self.diagnostics.clone(),
        )
        .with_portable_origins(origins)
    }

    #[must_use]
    pub fn usages(&self, selector: &JavaSymbolSelector) -> SymbolUsageListOutput {
        let definitions = self.matching_definitions(selector);
        let identities = definitions
            .iter()
            .map(|definition| definition.symbol.clone())
            .collect::<BTreeSet<_>>();
        let usages = self
            .usages
            .iter()
            .filter(|usage| identities.contains(&usage.target))
            .cloned()
            .collect::<Vec<_>>();
        let outcome = outcome_for_match_count(definitions.len());
        let owned_definitions = definitions.into_iter().cloned().collect::<Vec<_>>();
        let diagnostics =
            relevant_diagnostics(selector, &owned_definitions, &usages, &self.diagnostics);
        SymbolUsageListOutput::new(
            outcome,
            self.context.clone(),
            selector.to_output(),
            usages,
            diagnostics,
        )
    }

    pub(crate) fn definition_at_position(
        &self,
        request: &DefinitionAtPositionRequest,
        workspace: &JavaSourceWorkspace,
    ) -> DefinitionAtPositionResult {
        definition_at_position_from_parts(
            self.context.clone(),
            |selected_symbols| {
                self.definitions
                    .iter()
                    .chain(&self.location_definitions)
                    .filter(|definition| selected_symbols.contains(&definition.symbol))
                    .cloned()
                    .collect()
            },
            &self.usages,
            self.diagnostics.iter(),
            request,
            workspace,
        )
    }

    fn matching_definitions(
        &self,
        selector: &JavaSymbolSelector,
    ) -> Vec<&JavaSymbolDefinitionOutput> {
        let exact = self
            .definitions
            .iter()
            .filter(|definition| selector.matches_exact(&definition.symbol))
            .collect::<Vec<_>>();
        if exact.is_empty() {
            self.definitions
                .iter()
                .filter(|definition| selector.matches(&definition.symbol))
                .collect()
        } else {
            exact
        }
    }

    #[cfg(test)]
    fn build_from_parsed(
        context: JavaAnalysisContextOutput,
        files: Vec<JavaSyntaxFile>,
        visibility: BTreeSet<(String, String)>,
    ) -> Self {
        Self::build_from_parsed_mode(context, files, visibility, true, None, None, None)
    }

    fn build_from_parsed_mode(
        mut context: JavaAnalysisContextOutput,
        mut files: Vec<JavaSyntaxFile>,
        visibility: BTreeSet<(String, String)>,
        include_usages: bool,
        dependencies: Option<&DependencyJavaSymbolIndexBody>,
        resolution_dependencies: Option<&[JavaDependencyResolutionDefinition]>,
        live: Option<&JavaLiveDefinitionSurface>,
    ) -> Self {
        files.sort_by(|left, right| {
            (&left.report_path, &left.source_set).cmp(&(&right.report_path, &right.source_set))
        });
        JAVA_PARSER_FINGERPRINT.clone_into(&mut context.parser_fingerprint);

        let mut diagnostics = files
            .iter()
            .flat_map(|file| file.diagnostics.clone())
            .collect::<Vec<_>>();
        if let Some(dependencies) = dependencies {
            diagnostics.extend(dependencies.diagnostics.iter().cloned());
            add_dependency_source_sets(&mut context, dependencies);
        }
        if let Some(live) = live {
            diagnostics.extend(live.diagnostics.iter().cloned());
        }
        let mut types = collect_type_declarations(&files);
        if let Some(live) = live {
            append_live_types(live, &mut types);
        }
        if let Some(dependencies) = dependencies {
            append_dependency_types(dependencies, &mut types);
        }
        if let Some(resolution_dependencies) = resolution_dependencies {
            append_resolution_types(resolution_dependencies, &mut types);
        }
        let type_lookup = TypeLookup::new(&types, visibility);
        let (mut fields, mut methods, mut member_diagnostics) =
            collect_member_declarations(&files, &type_lookup);
        if let Some(live) = live {
            append_live_members(live, &mut fields, &mut methods);
        }
        if let Some(dependencies) = dependencies {
            append_dependency_members(dependencies, &mut fields, &mut methods);
        }
        if let Some(resolution_dependencies) = resolution_dependencies {
            append_resolution_members(resolution_dependencies, &mut fields, &mut methods);
        }
        fields.sort();
        fields.dedup();
        methods.sort();
        methods.dedup();
        diagnostics.append(&mut member_diagnostics);

        let field_lookup = member_lookup(fields.iter().map(FieldDeclaration::symbol));
        let method_lookup = member_lookup(methods.iter().map(MethodDeclaration::symbol));
        let resolution_files = files
            .iter()
            .enumerate()
            .map(|(sequence, file)| JavaFileFactIdentity {
                sequence: u64::try_from(sequence).unwrap_or(u64::MAX),
                report_path: file.report_path.clone(),
                source_set: file.source_set.clone(),
                source_hash: file.source_hash.clone(),
            })
            .collect();
        let model = JavaIndexModel {
            files,
            resolution: Arc::new(JavaDefinitionResolutionSurface {
                context: context.clone(),
                files: resolution_files,
                types,
                fields,
                methods,
                type_lookup,
                field_lookup,
                method_lookup,
                diagnostics: diagnostics.clone(),
            }),
        };
        Self::finish_build(context, &model, include_usages, dependencies, diagnostics)
    }

    fn finish_build(
        mut context: JavaAnalysisContextOutput,
        model: &JavaIndexModel,
        include_usages: bool,
        dependencies: Option<&DependencyJavaSymbolIndexBody>,
        mut diagnostics: Vec<JavaAnalysisDiagnosticOutput>,
    ) -> Self {
        let mut usages = dependencies
            .filter(|_| include_usages)
            .map_or_else(Vec::new, |dependencies| dependencies.usages.clone());
        let mut location_definitions = Vec::new();
        if include_usages {
            usages.extend(declaration_usages(model));
            for file_index in 0..model.files.len() {
                let (mut file_usages, mut file_diagnostics, mut file_location_definitions) =
                    collect_file_usages(model, file_index);
                usages.append(&mut file_usages);
                diagnostics.append(&mut file_diagnostics);
                location_definitions.append(&mut file_location_definitions);
            }
        }

        let mut definitions = model
            .resolution
            .types
            .iter()
            .filter_map(TypeDeclaration::output)
            .cloned()
            .chain(
                model
                    .resolution
                    .fields
                    .iter()
                    .filter_map(FieldDeclaration::output)
                    .cloned(),
            )
            .chain(
                model
                    .resolution
                    .methods
                    .iter()
                    .filter_map(MethodDeclaration::output)
                    .cloned(),
            )
            .collect::<Vec<_>>();
        definitions.sort();
        definitions.dedup();
        location_definitions.sort();
        location_definitions.dedup();
        usages.sort();
        usages.dedup();
        diagnostics.sort();
        diagnostics.dedup();
        let evidence = model
            .files
            .iter()
            .map(IndexSourceEvidence::from_file)
            .collect::<Vec<_>>();
        let mut fingerprint_definitions = definitions.clone();
        fingerprint_definitions.extend(location_definitions.iter().cloned());
        fingerprint_definitions.sort();
        fingerprint_definitions.dedup();
        context.index_fingerprint =
            index_fingerprint(&evidence, &fingerprint_definitions, &usages, &diagnostics);

        Self {
            context,
            definitions,
            location_definitions,
            usages,
            diagnostics,
        }
    }
}

fn outcome_for_match_count(count: usize) -> SymbolCommandOutcome {
    match count {
        0 => SymbolCommandOutcome::NoMatch,
        1 => SymbolCommandOutcome::Success,
        _ => SymbolCommandOutcome::Ambiguous,
    }
}

#[cfg(test)]
#[path = "java_symbol_index_tests.rs"]
mod tests;
