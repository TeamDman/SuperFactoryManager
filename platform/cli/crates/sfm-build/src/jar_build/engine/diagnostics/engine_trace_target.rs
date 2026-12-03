// Preserve the original engine target for build and runner tracing.
pub(in crate::jar_build::engine) const ENGINE_TRACE_TARGET: &str =
    concat!(env!("CARGO_CRATE_NAME"), "::jar_build::engine");
