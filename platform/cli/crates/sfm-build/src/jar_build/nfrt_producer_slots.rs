use crate::cancellation::CancellationToken;
use eyre::Result;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::time::Duration;

/// A cold build can request 4 GiB each for its host and its decompiler.
/// All targets in one invocation share these slots. Cache hits use none.
#[derive(Default)]
pub(super) struct NfrtProducerSlots {
    active: Mutex<usize>,
    released: Condvar,
}

const MAX_COLD_PRODUCERS: usize = 2;

impl NfrtProducerSlots {
    pub(super) fn acquire(&self, cancellation: &CancellationToken) -> Result<NfrtProducerSlot<'_>> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            cancellation.bail_if_cancelled()?;
            if *active < MAX_COLD_PRODUCERS {
                *active += 1;
                return Ok(NfrtProducerSlot(self));
            }
            (active, _) = self
                .released
                .wait_timeout(active, Duration::from_millis(50))
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

pub(super) struct NfrtProducerSlot<'a>(&'a NfrtProducerSlots);

impl Drop for NfrtProducerSlot<'_> {
    fn drop(&mut self) {
        let mut active = self.0.active.lock().unwrap_or_else(PoisonError::into_inner);
        *active -= 1;
        self.0.released.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn cold_producer_waits_for_either_slot_to_be_released() -> Result<()> {
        let slots = NfrtProducerSlots::default();
        let token = CancellationToken::new();
        let first = slots.acquire(&token)?;
        let _second = slots.acquire(&token)?;
        thread::scope(|scope| -> Result<()> {
            let (acquired, messages) = mpsc::channel();
            let slots = &slots;
            let token = &token;
            let worker = scope.spawn(move || -> Result<()> {
                let _third = slots.acquire(token)?;
                acquired.send(())?;
                Ok(())
            });
            assert!(matches!(
                messages.recv_timeout(Duration::from_millis(80)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            drop(first);
            messages.recv_timeout(Duration::from_secs(5))?;
            worker.join().unwrap()
        })
    }

    #[test]
    fn cancelled_waiter_never_needs_a_free_slot() -> Result<()> {
        let slots = NfrtProducerSlots::default();
        let token = CancellationToken::new();
        let first = slots.acquire(&token)?;
        let _second = slots.acquire(&token)?;
        let waiter = token.child_token();
        thread::scope(|scope| -> Result<()> {
            let (finished, messages) = mpsc::channel();
            let (started, ready) = mpsc::channel();
            let slots = &slots;
            let waiter = &waiter;
            let worker = scope.spawn(move || -> Result<()> {
                started.send(())?;
                finished.send(slots.acquire(waiter).is_err())?;
                Ok(())
            });
            ready.recv_timeout(Duration::from_secs(5))?;
            let waiting = messages.recv_timeout(Duration::from_millis(80));
            waiter.request_cancel("cancel cold dependency build");
            let cancelled = messages.recv_timeout(Duration::from_secs(5));
            drop(first);
            worker.join().unwrap()?;
            assert!(matches!(waiting, Err(mpsc::RecvTimeoutError::Timeout)));
            assert!(cancelled?);
            Ok(())
        })
    }
}
