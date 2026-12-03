pub(super) const WORKER_OUTPUT_LIMIT_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PassOutputMeasurements {
    pub(super) streamed_bytes: u64,
    pub(super) largest_worker_bytes: u64,
    pub(super) successful_workers: usize,
}

impl PassOutputMeasurements {
    pub(super) fn observe_worker_output(&mut self, output_bytes: u64) -> eyre::Result<()> {
        if output_bytes > WORKER_OUTPUT_LIMIT_BYTES {
            eyre::bail!(
                "dependency symbol index worker output exceeded {} bytes",
                WORKER_OUTPUT_LIMIT_BYTES
            );
        }
        self.streamed_bytes = self
            .streamed_bytes
            .checked_add(output_bytes)
            .ok_or_else(|| eyre::eyre!("dependency symbol index output byte count overflowed"))?;
        self.largest_worker_bytes = self.largest_worker_bytes.max(output_bytes);
        Ok(())
    }
}
