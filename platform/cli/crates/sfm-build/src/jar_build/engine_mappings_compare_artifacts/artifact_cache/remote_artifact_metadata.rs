use crate::cancellation::CancellationToken;
#[cfg(feature = "tracing_detailed")]
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use eyre::Context as _;
use reqwest::StatusCode;
use reqwest::blocking::Client;
#[cfg(feature = "tracing_detailed")]
use tracing::debug_span;

pub(in crate::jar_build::engine) fn download_text_optional(
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
) -> eyre::Result<String> {
    cancellation_token.bail_if_cancelled()?;
    let response = client
        .get(url)
        .send()
        .wrap_err_with(|| format!("Failed to request {url}"))?;
    cancellation_token.bail_if_cancelled()?;
    if response.status() == StatusCode::NOT_FOUND {
        eyre::bail!("not found");
    }
    if !response.status().is_success() {
        eyre::bail!("HTTP {}", response.status());
    }
    let text = response
        .text()
        .wrap_err_with(|| format!("Failed to read response body for {url}"))?;
    cancellation_token.bail_if_cancelled()?;
    Ok(text)
}

pub(in crate::jar_build::engine) fn remote_exists(
    cancellation_token: &CancellationToken,
    client: &Client,
    url: &str,
) -> eyre::Result<bool> {
    #[cfg(feature = "tracing_detailed")]
    let _span = debug_span!(target: ENGINE_TRACE_TARGET, "remote_exists", url).entered();
    cancellation_token.bail_if_cancelled()?;
    let response = client
        .head(url)
        .send()
        .wrap_err_with(|| format!("Failed to request {url}"))?;
    cancellation_token.bail_if_cancelled()?;
    if response.status() == StatusCode::METHOD_NOT_ALLOWED {
        return match download_text_optional(cancellation_token, client, url) {
            Ok(_) => Ok(true),
            Err(error) if cancellation_token.is_cancelled() => Err(error),
            Err(_) => Ok(false),
        };
    }
    Ok(response.status().is_success())
}
