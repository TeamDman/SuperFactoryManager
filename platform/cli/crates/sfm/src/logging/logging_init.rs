use crate::logging::logging_config::LoggingConfig;
use crate::logging::stop_after_layer::StopAfterLayer;
use crate::logging::terminal_event_layer::TerminalEventLayer;
use crate::startup_argv;
use sfm_core::cancellation::CancellationToken;
use std::path::PathBuf;
use tracing::info;
use tracing_error::ErrorLayer;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Registry;
use tracing_subscriber::fmt;
use tracing_subscriber::fmt::writer::BoxMakeWriter;
use tracing_subscriber::prelude::*;
use tracing_subscriber::util::SubscriberInitExt;

fn build_env_filter(config: &LoggingConfig, json: bool) -> EnvFilter {
    let directive = if json {
        &config.json_default_directive
    } else {
        &config.default_directive
    };
    let read_env = if json {
        config.json_read_env_filter
    } else {
        config.read_env_filter
    };
    let builder = EnvFilter::builder().with_default_directive(directive.clone());
    if read_env {
        builder.parse_lossy(config.environment.rust_log.as_deref().unwrap_or_default())
    } else {
        EnvFilter::default().add_directive(directive.clone())
    }
}

/// Initialize logging based on the provided configuration.
///
/// # Errors
///
/// This function will return an error if creating the log file or directories fails.
///
pub fn init_logging(
    config: &LoggingConfig,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    let (subscriber, json_log_path, tracy_requested) =
        configured_subscriber(config, cancellation_token)?;
    subscriber
        .try_init()
        .map_err(|error| eyre::eyre!("failed to initialize tracing subscriber: {error}"))?;
    if let Some(json_log_path) = json_log_path {
        info!(?json_log_path, "JSON log output initialized");
    }
    if tracy_requested {
        info!("Tracy profiling layer enabled");
    }
    Ok(())
}

pub(super) fn configured_subscriber(
    config: &LoggingConfig,
    cancellation_token: &CancellationToken,
) -> eyre::Result<(
    impl tracing::Subscriber + Send + Sync,
    Option<PathBuf>,
    bool,
)> {
    let subscriber = Registry::default();
    let terminal_layer = TerminalEventLayer {
        decorate: config.environment.terminal_color,
    }
    .with_filter(build_env_filter(config, false));
    let subscriber = subscriber.with(ErrorLayer::default()).with(terminal_layer);
    let subscriber = subscriber.with(
        config
            .stop_after
            .as_ref()
            .map(|zone| StopAfterLayer::new(zone, cancellation_token.clone())),
    );
    let prepared = super::persistent_log::prepare(config, cancellation_token)?;
    let path = prepared.as_ref().map(|log| log.path.clone());
    let json_layer = prepared.map(|log| {
        let writer = BoxMakeWriter::new(super::persistent_log_writer::LogWriter::new(log.file));
        fmt::layer()
            .json()
            .with_current_span(true)
            .with_span_list(true)
            .with_file(true)
            .with_target(false)
            .with_line_number(true)
            .event_format(startup_argv::StartupJsonFormatter::new(false))
            .with_writer(writer)
            .with_filter(build_env_filter(config, true))
    });
    let subscriber = subscriber.with(json_layer);
    #[cfg(feature = "tracy")]
    let tracy_requested = config.environment.tracy_requested;
    #[cfg(not(feature = "tracy"))]
    let tracy_requested = false;
    #[cfg(feature = "tracy")]
    let subscriber = subscriber.with(tracy_requested.then(tracing_tracy::TracyLayer::default));
    Ok((subscriber, path, tracy_requested))
}
