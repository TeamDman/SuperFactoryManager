//! Operational SDK extraction controls; never part of an SDK/cache identity.
use crate::cancellation::CancellationToken;
use std::thread::sleep;
use std::time::Duration;
use std::time::Instant;

pub(crate) const MAX_EXTRACTION_RATE: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy, Default)]
pub struct InstallControl<'a> {
    pub extraction_bytes_per_second: Option<u64>,
    pub cancellation: Option<&'a CancellationToken>,
}

impl InstallControl<'_> {
    /// # Errors
    /// Returns an error when the selected SDK installation fails its admission checks.
    pub fn validate(self, linux_tar: bool) -> eyre::Result<()> {
        if let Some(rate) = self.extraction_bytes_per_second {
            eyre::ensure!(
                linux_tar,
                "SDK extraction pacing requires a Linux tar artifact"
            );
            eyre::ensure!(
                (1..=MAX_EXTRACTION_RATE).contains(&rate),
                "SDK extraction rate must be 1..={MAX_EXTRACTION_RATE} bytes per second"
            );
        }
        self.checkpoint()
    }

    pub(crate) fn checkpoint(self) -> eyre::Result<()> {
        if let Some(cancel) = self.cancellation {
            cancel.bail_if_cancelled()?;
        }
        Ok(())
    }

    pub(super) fn pace(self, bytes: usize, started: Instant) -> eyre::Result<()> {
        let Some(rate) = self.extraction_bytes_per_second else {
            return Ok(());
        };
        let bytes = u64::try_from(bytes)?;
        let seconds = bytes / rate;
        let nanos = (u128::from(bytes % rate) * 1_000_000_000).div_ceil(u128::from(rate));
        let until = Instant::now() + Duration::new(seconds, u32::try_from(nanos)?);
        loop {
            self.checkpoint()?;
            eyre::ensure!(
                started.elapsed() < Duration::from_secs(3600),
                "SDK archive processing timed out"
            );
            let wait = until.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                return Ok(());
            }
            sleep(wait.min(Duration::from_millis(25)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdk_install_controls_reject_invalid_rates_and_cancel_before_child() -> eyre::Result<()> {
        for rate in [0, MAX_EXTRACTION_RATE + 1] {
            assert!(
                InstallControl {
                    extraction_bytes_per_second: Some(rate),
                    cancellation: None
                }
                .validate(true)
                .is_err()
            );
        }
        assert!(
            InstallControl {
                extraction_bytes_per_second: Some(1),
                cancellation: None
            }
            .validate(false)
            .is_err()
        );
        let cancel = CancellationToken::new();
        cancel.request_cancel("SDK test cancellation");
        let control = InstallControl {
            extraction_bytes_per_second: None,
            cancellation: Some(&cancel),
        };
        assert!(control.checkpoint().is_err());
        Ok(())
    }
}
