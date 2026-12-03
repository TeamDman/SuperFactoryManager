use std::time::Duration;

pub(super) fn parse_keep_open_seconds(input: &str) -> eyre::Result<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        eyre::bail!("--keep-open duration must not be empty");
    }
    duration_to_property_seconds(parse_keep_open_duration(trimmed)?)
}

fn parse_keep_open_duration(input: &str) -> eyre::Result<Duration> {
    match humantime::parse_duration(input) {
        Ok(duration) => Ok(duration),
        Err(error) if input.bytes().all(|byte| byte.is_ascii_digit()) => input
            .parse::<u64>()
            .map(Duration::from_secs)
            .map_err(|parse_error| {
                eyre::eyre!(
                    "Invalid --keep-open duration {input:?}: {error}; also failed to parse as seconds: {parse_error}"
                )
            }),
        Err(error) => Err(eyre::eyre!(
            "Invalid --keep-open duration {input:?}: {error}"
        )),
    }
}

fn duration_to_property_seconds(duration: Duration) -> eyre::Result<u64> {
    if duration.is_zero() {
        eyre::bail!("--keep-open duration must be greater than zero");
    }
    let seconds = duration
        .as_secs()
        .saturating_add(u64::from(duration.subsec_nanos() > 0));
    if seconds > i32::MAX as u64 {
        eyre::bail!("--keep-open duration must not exceed {} seconds", i32::MAX);
    }
    Ok(seconds)
}
