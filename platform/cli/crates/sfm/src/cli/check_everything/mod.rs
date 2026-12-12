//! Catalog-scoped synchronization and validation with per-invocation receipts.

mod check_everything_args;
mod context_state;
mod execution;
mod invoke_source_stage;
mod invoke_stage;
mod jar_preservation;
mod manifest;
mod matrix_inputs;
mod receipt;
mod record_output;
mod row;
mod run_mode;
mod selection;
mod stage;
mod stage_preflight;
mod stage_receipt;
mod started_stage;
mod summary;
mod sync_stage_log;
mod target_pipeline;

pub use check_everything_args::CheckEverythingArgs;
