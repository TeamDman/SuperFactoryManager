use super::super::super::DependencySymbolIndexCounts;
use super::super::super::DiagnosticSeverity;
use super::super::super::JavaAnalysisDiagnosticOutput;
use super::super::pass_accumulator::PassAccumulator;
use super::super::pass_accumulator::consume_worker_output;
use super::super::pass_output_measurements::PassOutputMeasurements;
use super::super::pass_output_measurements::WORKER_OUTPUT_LIMIT_BYTES;
use super::super::worker_output::WORKER_OUTPUT_SCHEMA;
use std::collections::BTreeSet;
use std::fs;
use std::fs::File;
use std::io::BufWriter;
use std::io::Write;

#[test]
fn streamed_spool_pass_accepts_more_than_the_legacy_aggregate_limit() {
    const LEGACY_PASS_OUTPUT_LIMIT_BYTES: u64 = 512 * 1024 * 1024;
    let mut measurements = PassOutputMeasurements::default();

    // Five individually bounded spools reproduce the aggregate condition
    // that used to abort a real branch refresh, without materializing a
    // 640 MiB test fixture. Aggregate volume is telemetry; the per-worker
    // spool and process memory ceilings are the safety boundaries.
    for _ in 0..5 {
        measurements
            .observe_worker_output(WORKER_OUTPUT_LIMIT_BYTES)
            .expect("each bounded worker spool should be accepted");
    }

    assert_eq!(measurements.streamed_bytes, 5 * WORKER_OUTPUT_LIMIT_BYTES);
    assert!(measurements.streamed_bytes > LEGACY_PASS_OUTPUT_LIMIT_BYTES);
    assert_eq!(measurements.largest_worker_bytes, WORKER_OUTPUT_LIMIT_BYTES);
    let error = measurements
        .observe_worker_output(WORKER_OUTPUT_LIMIT_BYTES + 1)
        .expect_err("an individual oversized worker spool must still fail");
    assert!(error.to_string().contains("worker output exceeded"));
}

#[test]
fn consumed_worker_spool_is_streamed_then_removed() {
    let temporary = tempfile::tempdir().expect("temporary spool directory");
    let worker_path = temporary.path().join("worker.ndjson");
    let records_path = temporary.path().join("records.ndjson");
    let diagnostic = JavaAnalysisDiagnosticOutput {
        code: "java.synthetic-spool-regression".to_owned(),
        severity: DiagnosticSeverity::Warning,
        message: "synthetic bounded spool".to_owned(),
        span: None,
    };
    fs::write(
        &worker_path,
        format!(
            "{WORKER_OUTPUT_SCHEMA}\ndiagnostic\t{}\n",
            facet_json::to_string(&diagnostic).expect("diagnostic JSON")
        ),
    )
    .expect("worker spool");
    let expected_bytes = fs::metadata(&worker_path)
        .expect("worker spool metadata")
        .len();
    let mut records = BufWriter::new(File::create(&records_path).expect("records destination"));
    let mut counts = DependencySymbolIndexCounts {
        source_files: 1,
        definitions: 0,
        usages: 0,
        diagnostics: 0,
    };
    let mut diagnostics_seen = BTreeSet::new();
    let mut accumulator = PassAccumulator {
        records: &mut records,
        resolution: None,
        counts: &mut counts,
        diagnostics_seen: &mut diagnostics_seen,
        output: PassOutputMeasurements::default(),
    };

    assert_eq!(
        consume_worker_output(&worker_path, &mut accumulator)
            .expect("consume bounded worker spool"),
        expected_bytes
    );
    assert_eq!(accumulator.output.streamed_bytes, expected_bytes);
    assert_eq!(accumulator.output.successful_workers, 1);
    records.flush().expect("flush streamed records");

    assert!(!worker_path.exists(), "consumed spool must not accumulate");
    assert_eq!(counts.diagnostics, 1);
    assert!(
        fs::read_to_string(records_path)
            .expect("streamed records")
            .contains("diagnostic\t")
    );
}
