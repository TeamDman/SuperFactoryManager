use super::super::super::DependencyJavaSymbolIndexBody;
use super::super::pass_output_measurements::WORKER_OUTPUT_LIMIT_BYTES;
use super::super::symbol_route::is_type;
use super::super::worker_entrypoint::run_worker_request;
use super::super::worker_pass::WorkerPass;
use super::super::worker_pass_execution::WORKER_CHUNK_SIZE;
use super::super::worker_request::WORKER_SCHEMA;
use super::super::worker_request::WorkerRequest;
use super::super::worker_source_file::WorkerSourceFile;
use super::fixtures::context;
use super::fixtures::read_body;
use super::fixtures::read_legacy_body;
use super::fixtures::write_resolution_body;
use std::env::var_os;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

#[test]
#[ignore = "requires SFM_REAL_JAVA_SOURCE_ROOT"]
fn real_dependency_source_shard_is_compact_and_finds_multiline_edit_box() {
    let root = PathBuf::from(
        var_os("SFM_REAL_JAVA_SOURCE_ROOT")
            .expect("SFM_REAL_JAVA_SOURCE_ROOT must name an acquired source tree"),
    );
    let mut paths = walkdir::WalkDir::new(&root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_file()
                && entry.path().extension().and_then(|value| value.to_str()) == Some("java")
        })
        .map(walkdir::DirEntry::into_path)
        .collect::<Vec<_>>();
    paths.sort();
    let multiline = paths
        .iter()
        .find(|path| path.ends_with("net/minecraft/client/gui/components/MultiLineEditBox.java"))
        .cloned()
        .expect("MultiLineEditBox.java in acquired source tree");
    paths.retain(|path| path != &multiline);
    paths.truncate(WORKER_CHUNK_SIZE - 1);
    paths.push(multiline);
    paths.sort();
    assert_eq!(paths.len(), WORKER_CHUNK_SIZE);

    let temporary = tempfile::tempdir().expect("temporary worker output");
    let output = temporary.path().join("output.json");
    let started = Instant::now();
    run_worker_request(WorkerRequest {
        schema: WORKER_SCHEMA.to_owned(),
        pass: WorkerPass::Types,
        context: context(),
        files: paths
            .into_iter()
            .map(|path| WorkerSourceFile {
                report_path: format!(
                    "dependency/minecraft/main/minecraft-pipeline/{}",
                    path.strip_prefix(&root)
                        .expect("source below root")
                        .to_string_lossy()
                        .replace('\\', "/")
                ),
                path: path.display().to_string(),
                source_set: "dependency:minecraft:main".to_owned(),
            })
            .collect(),
        jdk_context_path: None,
        resolution_body_path: None,
        output_path: output.display().to_string(),
    })
    .expect("real source worker shard");
    let output_bytes = fs::metadata(&output).expect("worker output metadata").len();
    let body = read_body(output).expect("typed real worker output");
    tracing::info!(
        "real dependency shard: files={} definitions={} diagnostics={} bytes={} elapsed_ms={}",
        WORKER_CHUNK_SIZE,
        body.definitions.len(),
        body.diagnostics.len(),
        output_bytes,
        started.elapsed().as_millis()
    );
    assert!(output_bytes <= WORKER_OUTPUT_LIMIT_BYTES);
    assert!(body.definitions.iter().any(|definition| {
        definition.symbol.qualified_name == "net.minecraft.client.gui.components.MultiLineEditBox"
    }));
}

#[test]
#[ignore = "requires SFM_REAL_DEPENDENCY_TYPE_BODY and SFM_REAL_DEPENDENCY_WORKER_REQUEST"]
fn real_dependency_member_shard_resolves_against_compact_type_index() {
    let type_body_path = PathBuf::from(
        var_os("SFM_REAL_DEPENDENCY_TYPE_BODY")
            .expect("SFM_REAL_DEPENDENCY_TYPE_BODY must name a retained type-pass body"),
    );
    let request_path = var_os("SFM_REAL_DEPENDENCY_WORKER_REQUEST")
        .expect("SFM_REAL_DEPENDENCY_WORKER_REQUEST must name a retained worker request");
    let type_body = if type_body_path.is_dir() {
        let mut outputs = fs::read_dir(&type_body_path)
            .expect("list retained type-pass directory")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with("Types-") && name.ends_with("-output.json")
                    })
            })
            .collect::<Vec<_>>();
        outputs.sort();
        let mut combined = DependencyJavaSymbolIndexBody::new(Vec::new(), Vec::new(), Vec::new());
        for output in outputs {
            let mut body = read_legacy_body(output).expect("read retained type worker output");
            combined.definitions.append(&mut body.definitions);
            combined.diagnostics.append(&mut body.diagnostics);
        }
        DependencyJavaSymbolIndexBody::new(combined.definitions, Vec::new(), combined.diagnostics)
    } else {
        read_legacy_body(type_body_path).expect("read retained type-pass body")
    };
    let request_text = fs::read_to_string(request_path).expect("read retained request");
    let mut request: WorkerRequest =
        facet_json::from_str(&request_text).expect("parse retained request");
    let temporary = tempfile::tempdir().expect("temporary member worker files");
    let resolution_path = temporary.path().join("types.tsv");
    let output_path = temporary.path().join("members.json");
    write_resolution_body(&resolution_path, &type_body.definitions)
        .expect("write compact type index");
    request.schema = WORKER_SCHEMA.to_owned();
    request.pass = WorkerPass::Members;
    request.resolution_body_path = Some(resolution_path.display().to_string());
    request.output_path = output_path.display().to_string();

    run_worker_request(request).expect("member shard should resolve under compact types");
    let body = read_body(output_path).expect("read member output");
    assert!(
        body.definitions
            .iter()
            .all(|definition| !is_type(definition.symbol.kind))
    );
}
