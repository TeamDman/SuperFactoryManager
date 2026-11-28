//! Live slow-operation and expected-duration overrun monitoring.
//!
//! Tracks active long-running phases and commands on a single lightweight
//! background thread (idle with zero CPU when no guards are active). Emits
//! immediate `tracing::warn!` diagnostics when either:
//! - live elapsed time reaches `2x`, `4x`, `8x`, ... of the expected budget, or
//! - projected total time (`elapsed + eta`) reaches `3x` the expected budget
//!   after an initial warm-up window, so a 2-minute job trending toward 60
//!   minutes is flagged right away rather than an hour later.

use std::collections::BTreeMap;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

const INITIAL_ELAPSED_MULTIPLIER: u32 = 2;
const PROJECTED_OVERRUN_MULTIPLIER: f64 = 3.0;
const PROJECTED_MIN_ELAPSED: Duration = Duration::from_secs(3);

/// Sensible expected duration budgets for known projection/build phases.
#[must_use]
pub(crate) fn expected_duration_for_phase(phase: &str) -> Duration {
    match phase {
        "select_projection_inputs" | "derive_native_source_fingerprint" => Duration::from_secs(2),
        "read_and_render_selected_inputs"
        | "read_generated_outputs"
        | "check_generated_ownership"
        | "recheck_generated_inputs"
        | "recheck_authored_inputs"
        | "development_output_sync" => Duration::from_secs(5),
        "collect_catalog_project"
        | "development_preparation"
        | "prepare_projection_identity"
        | "warm_sdk_acquire_image" => Duration::from_secs(10),
        "resolve_native_build_plan"
        | "prepare_native_operation"
        | "manifest"
        | "verify_matrix" => Duration::from_secs(15),
        "projection_operation" => Duration::from_secs(60),
        _ => Duration::from_secs(30),
    }
}

/// Sensible expected duration budgets for top-level matrix/build stages.
#[must_use]
pub(crate) fn expected_duration_for_stage(stage: &str) -> Duration {
    match stage {
        "check" => Duration::from_secs(10),
        "sync" => Duration::from_secs(15),
        "compile" => Duration::from_secs(120),
        "jar" => Duration::from_secs(180),
        "junit" => Duration::from_secs(240),
        "headless" => Duration::from_secs(360),
        _ => Duration::from_secs(120),
    }
}

struct ActiveOperation {
    label: String,
    started: Instant,
    expected: Duration,
    next_multiplier: u32,
    projected_warned: bool,
    on_overrun: Option<Box<dyn Fn(OverrunEvent) + Send + Sync>>,
}

#[derive(Clone, Debug)]
pub(crate) struct OverrunEvent {
    pub(crate) label: String,
    pub(crate) elapsed: Duration,
    pub(crate) expected: Duration,
    pub(crate) projected_total: Option<Duration>,
    pub(crate) multiplier: f64,
}

#[derive(Default)]
struct RegistryState {
    active: BTreeMap<u64, ActiveOperation>,
}

struct WatchdogRegistry {
    state: Mutex<RegistryState>,
    wakeup: Condvar,
    next_id: AtomicU64,
}

impl WatchdogRegistry {
    fn global() -> &'static Self {
        static INSTANCE: OnceLock<WatchdogRegistry> = OnceLock::new();
        INSTANCE.get_or_init(|| {
            let registry = Self {
                state: Mutex::new(RegistryState::default()),
                wakeup: Condvar::new(),
                next_id: AtomicU64::new(1),
            };
            registry
        })
    }

    fn ensure_worker_started() {
        static WORKER: OnceLock<()> = OnceLock::new();
        WORKER.get_or_init(|| {
            let _ = thread::Builder::new()
                .name("sfm-duration-watchdog".to_owned())
                .spawn(|| Self::global().run_loop());
        });
    }

    fn run_loop(&self) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        loop {
            let now = Instant::now();
            let mut due_events = Vec::new();
            let mut next_deadline: Option<Instant> = None;

            for op in guard.active.values_mut() {
                if op.expected.is_zero() {
                    continue;
                }
                let threshold = op.expected.saturating_mul(op.next_multiplier);
                let deadline = op.started + threshold;
                if now >= deadline {
                    let elapsed = now.saturating_duration_since(op.started);
                    let multiplier = elapsed.as_secs_f64() / op.expected.as_secs_f64();
                    let event = OverrunEvent {
                        label: op.label.clone(),
                        elapsed,
                        expected: op.expected,
                        projected_total: None,
                        multiplier,
                    };
                    if let Some(cb) = &op.on_overrun {
                        cb(event.clone());
                    }
                    due_events.push(event);
                    op.next_multiplier = op.next_multiplier.saturating_mul(2).max(2);
                    let updated_deadline =
                        op.started + op.expected.saturating_mul(op.next_multiplier);
                    next_deadline = Some(match next_deadline {
                        Some(current) => current.min(updated_deadline),
                        None => updated_deadline,
                    });
                } else {
                    next_deadline = Some(match next_deadline {
                        Some(current) => current.min(deadline),
                        None => deadline,
                    });
                }
            }

            // Drop lock before logging so tracing subscribers never deadlock with the registry.
            drop(guard);
            for event in due_events {
                emit_overrun_warning(&event, "live_elapsed");
            }
            let Ok(reacquired) = self.state.lock() else {
                return;
            };
            guard = reacquired;

            if guard.active.is_empty() {
                let Ok(waited) = self.wakeup.wait(guard) else {
                    return;
                };
                guard = waited;
            } else {
                let sleep_for = next_deadline
                    .map(|deadline| deadline.saturating_duration_since(Instant::now()))
                    .unwrap_or_else(|| Duration::from_secs(1))
                    .clamp(Duration::from_millis(20), Duration::from_secs(5));
                let Ok((waited, _)) = self.wakeup.wait_timeout(guard, sleep_for) else {
                    return;
                };
                guard = waited;
            }
        }
    }
}

fn format_short_duration(duration: Duration) -> String {
    let millis = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
    if millis < 1000 {
        format!("{millis}ms")
    } else {
        humantime::format_duration(Duration::from_secs(millis.div_ceil(1000))).to_string()
    }
}

fn emit_overrun_warning(event: &OverrunEvent, kind: &'static str) {
    let elapsed_human = format_short_duration(event.elapsed);
    let expected_human = format_short_duration(event.expected);
    if let Some(projected) = event.projected_total {
        let projected_human = format_short_duration(projected);
        tracing::warn!(
            operation = %event.label,
            kind,
            elapsed_ms = u64::try_from(event.elapsed.as_millis()).unwrap_or(u64::MAX),
            expected_ms = u64::try_from(event.expected.as_millis()).unwrap_or(u64::MAX),
            projected_total_ms = u64::try_from(projected.as_millis()).unwrap_or(u64::MAX),
            multiplier = format!("{:.1}x", event.multiplier),
            "PERFORMANCE OVERRUN: {} has run for {} and is projected to take {} (expected <= {}, {:.1}x budget)",
            event.label,
            elapsed_human,
            projected_human,
            expected_human,
            event.multiplier,
        );
    } else {
        tracing::warn!(
            operation = %event.label,
            kind,
            elapsed_ms = u64::try_from(event.elapsed.as_millis()).unwrap_or(u64::MAX),
            expected_ms = u64::try_from(event.expected.as_millis()).unwrap_or(u64::MAX),
            multiplier = format!("{:.1}x", event.multiplier),
            "PERFORMANCE OVERRUN: {} has been running for {} (expected <= {}, {:.1}x budget)",
            event.label,
            elapsed_human,
            expected_human,
            event.multiplier,
        );
    }
}

/// Active duration guard that unregisters on drop and warns if the operation
/// ran past its expected budget.
pub(crate) struct DurationWatchdogGuard {
    id: u64,
    label: String,
    started: Instant,
    expected: Duration,
}

impl DurationWatchdogGuard {
    pub(crate) fn start(label: impl Into<String>, expected: Duration) -> Self {
        Self::start_with_callback(label, expected, None)
    }

    fn start_with_callback(
        label: impl Into<String>,
        expected: Duration,
        on_overrun: Option<Box<dyn Fn(OverrunEvent) + Send + Sync>>,
    ) -> Self {
        let label = label.into();
        let started = Instant::now();
        let registry = WatchdogRegistry::global();
        WatchdogRegistry::ensure_worker_started();
        let id = registry.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = registry.state.lock() {
            guard.active.insert(
                id,
                ActiveOperation {
                    label: label.clone(),
                    started,
                    expected,
                    next_multiplier: INITIAL_ELAPSED_MULTIPLIER,
                    projected_warned: false,
                    on_overrun,
                },
            );
            registry.wakeup.notify_one();
        }
        Self {
            id,
            label,
            started,
            expected,
        }
    }

    /// Feed measured progress + phase ETA so an extreme trajectory (e.g., 60m
    /// projected for a 2m budget) warns immediately instead of waiting.
    pub(crate) fn check_projected_total(&self, elapsed: Duration, eta: Option<Duration>) {
        self.check_projected_total_with_min(elapsed, eta, PROJECTED_MIN_ELAPSED);
    }

    fn check_projected_total_with_min(
        &self,
        elapsed: Duration,
        eta: Option<Duration>,
        min_elapsed: Duration,
    ) {
        let Some(eta) = eta else {
            return;
        };
        if self.expected.is_zero() || elapsed < min_elapsed {
            return;
        }
        let projected_total = elapsed.saturating_add(eta);
        let multiplier = projected_total.as_secs_f64() / self.expected.as_secs_f64();
        if multiplier < PROJECTED_OVERRUN_MULTIPLIER {
            return;
        }
        let registry = WatchdogRegistry::global();
        let event = {
            let Ok(mut guard) = registry.state.lock() else {
                return;
            };
            let Some(op) = guard.active.get_mut(&self.id) else {
                return;
            };
            if op.projected_warned {
                return;
            }
            op.projected_warned = true;
            let event = OverrunEvent {
                label: op.label.clone(),
                elapsed,
                expected: op.expected,
                projected_total: Some(projected_total),
                multiplier,
            };
            if let Some(cb) = &op.on_overrun {
                cb(event.clone());
            }
            event
        };
        emit_overrun_warning(&event, "projected_eta");
    }
}

impl Drop for DurationWatchdogGuard {
    fn drop(&mut self) {
        let elapsed = self.started.elapsed();
        let registry = WatchdogRegistry::global();
        if let Ok(mut guard) = registry.state.lock() {
            guard.active.remove(&self.id);
        }
        if !self.expected.is_zero() && elapsed >= self.expected.saturating_mul(INITIAL_ELAPSED_MULTIPLIER) {
            let multiplier = elapsed.as_secs_f64() / self.expected.as_secs_f64();
            emit_overrun_warning(
                &OverrunEvent {
                    label: self.label.clone(),
                    elapsed,
                    expected: self.expected,
                    projected_total: None,
                    multiplier,
                },
                "completed_slow",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn live_watchdog_fires_when_operation_exceeds_twice_expected_duration() {
        let events: Arc<Mutex<Vec<OverrunEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let _guard = DurationWatchdogGuard::start_with_callback(
            "unit_test_slow_phase",
            Duration::from_millis(30),
            Some(Box::new(move |event| {
                sink.lock().expect("test lock").push(event);
            })),
        );
        thread::sleep(Duration::from_millis(120));
        let recorded = events.lock().expect("test lock");
        assert!(
            !recorded.is_empty(),
            "watchdog should fire live overrun warning once elapsed >= 2x expected"
        );
        assert_eq!(recorded[0].label, "unit_test_slow_phase");
        assert!(recorded[0].multiplier >= 2.0);
    }

    #[test]
    fn projected_eta_overrun_flags_immediately_and_only_once() {
        let events: Arc<Mutex<Vec<OverrunEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let guard = DurationWatchdogGuard::start_with_callback(
            "unit_test_projected_60m_vs_2m",
            Duration::from_secs(120),
            Some(Box::new(move |event| {
                sink.lock().expect("test lock").push(event);
            })),
        );
        // 10s elapsed, 59m50s remaining -> 60m total vs 2m budget (30x!)
        guard.check_projected_total_with_min(
            Duration::from_secs(10),
            Some(Duration::from_secs(3590)),
            Duration::from_secs(1),
        );
        guard.check_projected_total_with_min(
            Duration::from_secs(12),
            Some(Duration::from_secs(3588)),
            Duration::from_secs(1),
        );
        let recorded = events.lock().expect("test lock");
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].projected_total == Some(Duration::from_secs(3600)));
        assert!((recorded[0].multiplier - 30.0).abs() < 0.01);
    }

    #[test]
    fn fast_operation_within_budget_emits_no_overrun() {
        let events: Arc<Mutex<Vec<OverrunEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        {
            let guard = DurationWatchdogGuard::start_with_callback(
                "unit_test_fast_phase",
                Duration::from_secs(10),
                Some(Box::new(move |event| {
                    sink.lock().expect("test lock").push(event);
                })),
            );
            guard.check_projected_total(Duration::from_secs(1), Some(Duration::from_secs(2)));
        }
        assert!(events.lock().expect("test lock").is_empty());
    }
}
