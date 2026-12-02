use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaSourceRootKind;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::JavaSourceSetOutput;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::JavaUsageKind;
use crate::java_analysis::ResolutionConfidence;

pub(super) fn raw_usage(index: usize) -> JavaSymbolUsageOutput {
    let byte = u64::try_from(index).expect("fixture index");
    JavaSymbolUsageOutput {
        target: JavaSymbolIdentityOutput {
            kind: JavaSymbolKind::Class,
            owner: "example".to_owned(),
            name: "Target".to_owned(),
            descriptor: None,
            qualified_name: "example.Target".to_owned(),
        },
        kind: JavaUsageKind::TypeReference,
        span: JavaSourceSpanOutput {
            path: format!("source/example/Use{index:08}.java"),
            source_set: "scenario".to_owned(),
            source_hash: format!("blake3:{index:064x}"),
            start_byte: byte,
            end_byte: byte.saturating_add(1),
            start_line: byte.saturating_add(1),
            start_column: 1,
            end_line: byte.saturating_add(1),
            end_column: 2,
        },
        confidence: ResolutionConfidence::Resolved,
    }
}

pub(super) fn context(source_sets: &[(&str, &[&str])]) -> JavaAnalysisContextOutput {
    JavaAnalysisContextOutput {
        branch: "1.19.2".to_owned(),
        minecraft_version: "1.19.2".to_owned(),
        java_release: "17".to_owned(),
        jdk: "jdk-17".to_owned(),
        source_roots: vec![JavaSourceRootOutput {
            id: "scenario".to_owned(),
            source_set: "scenario".to_owned(),
            path: "source".to_owned(),
            kind: JavaSourceRootKind::Custom,
            exists: true,
        }],
        source_sets: source_sets
            .iter()
            .map(|(id, visible)| JavaSourceSetOutput {
                id: (*id).to_owned(),
                visible_source_sets: visible.iter().map(|value| (*value).to_owned()).collect(),
            })
            .collect(),
        source_exclusions: Vec::new(),
        classpath_mode: JavaClasspathMode::Isolated,
        classpath_fingerprint: "blake3:isolated".to_owned(),
        parser_fingerprint: String::new(),
        index_fingerprint: String::new(),
    }
}

pub(super) fn dependency_type(qualified_name: &str) -> DependencyJavaSymbolIndexBody {
    let (owner, name) = qualified_name
        .rsplit_once('.')
        .expect("dependency type has a package");
    let span = JavaSourceSpanOutput {
        path: format!(
            "dependency/minecraft/main/pipeline/{}.java",
            qualified_name.replace('.', "/")
        ),
        source_set: "dependency:minecraft:main".to_owned(),
        source_hash: "blake3:dependency-source".to_owned(),
        start_byte: 0,
        end_byte: 1,
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 2,
    };
    DependencyJavaSymbolIndexBody::new(
        vec![JavaSymbolDefinitionOutput {
            symbol: JavaSymbolIdentityOutput {
                kind: JavaSymbolKind::Class,
                owner: owner.to_owned(),
                name: name.to_owned(),
                descriptor: None,
                qualified_name: qualified_name.to_owned(),
            },
            identifier_span: span.clone(),
            declaration_span: span,
            confidence: ResolutionConfidence::Resolved,
        }],
        Vec::new(),
        Vec::new(),
    )
}
