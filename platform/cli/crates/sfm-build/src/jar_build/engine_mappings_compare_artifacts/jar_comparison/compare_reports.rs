use crate::jar_build::engine::ChangedEntry;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::JarCompareReport;
use crate::jar_build::engine::TargetJarCompareReport;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use tracing::info;

pub(in crate::jar_build::engine) fn emit_compare_report(report: &JarCompareReport) {
    info!(target: ENGINE_TRACE_TARGET, "Gradle jar: {}", report.gradle_jar.display());
    info!(target: ENGINE_TRACE_TARGET, "Rust jar:   {}", report.rust_jar.display());
    info!(target: ENGINE_TRACE_TARGET, "Compared entries: {}", report.compared_entries);
    info!(target: ENGINE_TRACE_TARGET, "Gradle entries:   {}", report.total_gradle_entries);
    info!(target: ENGINE_TRACE_TARGET, "Rust entries:     {}", report.total_rust_entries);
    info!(target: ENGINE_TRACE_TARGET, "Missing entries:  {}", report.missing_entries.len());
    info!(target: ENGINE_TRACE_TARGET, "Extra entries:    {}", report.extra_entries.len());
    info!(target: ENGINE_TRACE_TARGET, "Changed entries:  {}", report.changed_entries.len());
    info!(target: ENGINE_TRACE_TARGET,
        "Manifest changed: {}",
        if report.manifest.changed { "yes" } else { "no" }
    );

    emit_string_list("Missing", &report.missing_entries);
    emit_string_list("Extra", &report.extra_entries);
    emit_changed_entries(&report.changed_entries);

    if report.matches {
        info!(target: ENGINE_TRACE_TARGET, "Jar comparison passed: normalized jars match.");
    } else {
        info!(target: ENGINE_TRACE_TARGET, "Jar comparison failed: normalized jars differ.");
    }
}

fn emit_string_list(label: &str, entries: &[String]) {
    if entries.is_empty() {
        return;
    }

    info!(target: ENGINE_TRACE_TARGET, "{label} entry sample:");
    for entry in entries.iter().take(20) {
        info!(target: ENGINE_TRACE_TARGET, " - {entry}");
    }
    if entries.len() > 20 {
        info!(target: ENGINE_TRACE_TARGET, " - ... {} more", entries.len() - 20);
    }
}

fn emit_changed_entries(entries: &[ChangedEntry]) {
    if entries.is_empty() {
        return;
    }

    info!(target: ENGINE_TRACE_TARGET, "Changed entry sample:");
    for entry in entries.iter().take(20) {
        info!(target: ENGINE_TRACE_TARGET,
            " - {} (gradle {}, rust {})",
            entry.path,
            entry.gradle_hash,
            entry.rust_hash
        );
    }
    if entries.len() > 20 {
        info!(target: ENGINE_TRACE_TARGET, " - ... {} more", entries.len() - 20);
    }
}

pub(in crate::jar_build::engine) fn write_compare_reports(
    reports: &[TargetJarCompareReport],
    requested_path: Option<&Path>,
) -> eyre::Result<()> {
    let Some(path) = requested_path else {
        return Ok(());
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = if reports.len() == 1 {
        facet_json::to_string_pretty(&reports[0].report)?
    } else {
        facet_json::to_string_pretty(reports)?
    };
    fs::write(path, json).wrap_err_with(|| format!("Failed to write {}", path.display()))?;
    Ok(())
}
