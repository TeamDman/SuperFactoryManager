use super::super::worker_invocation::WorkerInvocation;
use super::super::worker_invocation::write_worker_request;
use super::super::worker_pass::WorkerPass;
use super::super::worker_request::WORKER_SCHEMA;
use super::super::worker_request::read_worker_request;
use super::super::worker_source_file::WorkerSourceFile;
use super::fixtures::context;
use std::fs;

#[test]
fn worker_line_protocol_round_trips_shared_context_and_file_records() {
    let temporary = tempfile::tempdir().expect("worker protocol directory");
    let context_path = temporary.path().join("context.json");
    let request_path = temporary.path().join("request.tsv");
    fs::write(
        &context_path,
        facet_json::to_string(&context()).expect("context JSON"),
    )
    .expect("context file");
    write_worker_request(
        &request_path,
        &WorkerInvocation {
            pass: WorkerPass::Members,
            files: vec![WorkerSourceFile {
                path: "C:\\sources\\A.java".to_owned(),
                report_path: "dependency/example/A.java".to_owned(),
                source_set: "dependency:example".to_owned(),
            }],
            jdk_context_path: Some("C:\\cache\\jdk-context.json".to_owned()),
            resolution_body_path: Some("C:\\cache\\types.tsv".to_owned()),
            output_path: "C:\\output\\members.ndjson".to_owned(),
        },
        &context_path,
    )
    .expect("write request");

    let request = read_worker_request(&request_path).expect("read request");
    assert_eq!(request.schema, WORKER_SCHEMA);
    assert_eq!(request.pass, WorkerPass::Members);
    assert_eq!(request.context, context());
    assert_eq!(request.files.len(), 1);
    assert_eq!(request.files[0].report_path, "dependency/example/A.java");
    assert_eq!(
        request.jdk_context_path.as_deref(),
        Some("C:\\cache\\jdk-context.json")
    );
    assert_eq!(
        request.resolution_body_path.as_deref(),
        Some("C:\\cache\\types.tsv")
    );
    assert_eq!(request.output_path, "C:\\output\\members.ndjson");
}
