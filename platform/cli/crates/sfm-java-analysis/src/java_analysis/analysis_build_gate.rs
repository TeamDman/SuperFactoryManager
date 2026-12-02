use crate::cancellation::CancellationToken;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;

#[derive(Default)]
pub(super) struct AnalysisBuildGate {
    building: Mutex<bool>,
    available: Condvar,
}

impl AnalysisBuildGate {
    pub(super) fn acquire(
        &self,
        cancellation_token: &CancellationToken,
    ) -> eyre::Result<AnalysisBuildGuard<'_>> {
        let mut building = self.building.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            cancellation_token.bail_if_cancelled()?;
            if !*building {
                *building = true;
                return Ok(AnalysisBuildGuard(self));
            }
            // Completion wakes waiters immediately. The timeout lets a waiter
            // observe cancellation even when the active builder is still running.
            (building, _) = self
                .available
                .wait_timeout(building, Duration::from_millis(25))
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

pub(super) struct AnalysisBuildGuard<'a>(&'a AnalysisBuildGate);

impl Drop for AnalysisBuildGuard<'_> {
    fn drop(&mut self) {
        *self
            .0
            .building
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = false;
        self.0.available.notify_all();
    }
}
