use super::JavaDependencyResolutionDefinition;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaSourceRootKind;
use crate::java_analysis::JavaSourceSetOutput;
use std::collections::BTreeSet;

pub(super) fn dependency_source_sets(
    dependencies: &DependencyJavaSymbolIndexBody,
) -> BTreeSet<String> {
    dependencies
        .definitions
        .iter()
        .flat_map(|definition| {
            [
                definition.identifier_span.source_set.clone(),
                definition.declaration_span.source_set.clone(),
            ]
        })
        .chain(
            dependencies
                .usages
                .iter()
                .map(|usage| usage.span.source_set.clone()),
        )
        .chain(
            dependencies
                .diagnostics
                .iter()
                .filter_map(|diagnostic| diagnostic.span.as_ref())
                .map(|span| span.source_set.clone()),
        )
        .collect()
}

pub(super) fn resolution_dependency_source_sets(
    dependencies: &[JavaDependencyResolutionDefinition],
) -> BTreeSet<String> {
    dependencies
        .iter()
        .map(|definition| definition.source_set.clone())
        .collect()
}

pub(super) fn add_dependency_source_sets(
    context: &mut JavaAnalysisContextOutput,
    dependencies: &DependencyJavaSymbolIndexBody,
) {
    let dependency_sets = dependency_source_sets(dependencies);
    let jdk_sets = context
        .source_roots
        .iter()
        .filter(|root| root.kind == JavaSourceRootKind::Jdk)
        .map(|root| root.source_set.clone())
        .collect::<BTreeSet<_>>();
    let mut dependency_visibility = dependency_sets.clone();
    dependency_visibility.extend(jdk_sets.iter().cloned());
    for source_set in &mut context.source_sets {
        source_set
            .visible_source_sets
            .extend(dependency_sets.iter().cloned());
        if dependency_sets.contains(&source_set.id) {
            source_set
                .visible_source_sets
                .extend(jdk_sets.iter().cloned());
        }
        source_set.visible_source_sets.sort();
        source_set.visible_source_sets.dedup();
    }
    for source_set in &dependency_sets {
        if context
            .source_sets
            .iter()
            .any(|existing| existing.id == *source_set)
        {
            continue;
        }
        context.source_sets.push(JavaSourceSetOutput {
            id: source_set.clone(),
            visible_source_sets: dependency_visibility.iter().cloned().collect(),
        });
    }
    context
        .source_sets
        .sort_by(|left, right| left.id.cmp(&right.id));
}

#[cfg(test)]
mod tests {
    use super::super::test_fixtures::context;
    use super::super::test_fixtures::dependency_type;
    use super::add_dependency_source_sets;
    use crate::java_analysis::JavaSourceRootKind;
    use crate::java_analysis::JavaSourceRootOutput;

    #[test]
    fn dependency_source_sets_inherit_jdk_visibility_added_before_them() {
        let mut context = context(&[
            ("main", &["main", "jdk:fixture"]),
            ("jdk:fixture", &["main", "jdk:fixture"]),
        ]);
        context.source_roots.push(JavaSourceRootOutput {
            id: "jdk-fixture".to_owned(),
            source_set: "jdk:fixture".to_owned(),
            path: "jdk".to_owned(),
            kind: JavaSourceRootKind::Jdk,
            exists: true,
        });

        add_dependency_source_sets(&mut context, &dependency_type("example.Dependency"));

        let dependency = context
            .source_sets
            .iter()
            .find(|source_set| source_set.id == "dependency:minecraft:main")
            .expect("dependency source set should be declared");
        assert_eq!(
            dependency.visible_source_sets,
            ["dependency:minecraft:main", "jdk:fixture"]
        );
    }
}
