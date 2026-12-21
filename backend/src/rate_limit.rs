use crate::error::ApiError;
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, SemaphorePermit};
use uuid::Uuid;

const WINDOW: Duration = Duration::from_secs(60);
const MAX_ACTORS: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Operation {
    ManualMonitoring,
    Diagnostic,
    Report,
    Archive,
    AnalyticsRefresh,
    AlertDispatch,
    RuleCompile,
}

const POLICIES: &[(Operation, u32, u32, usize)] = &[
    // (operation, units per account per minute, process units per minute, concurrent requests)
    (Operation::ManualMonitoring, 100, 300, 4),
    (Operation::Diagnostic, 4, 12, 3),
    (Operation::Report, 8, 24, 3),
    (Operation::Archive, 8, 16, 2),
    (Operation::AnalyticsRefresh, 3, 6, 1),
    (Operation::AlertDispatch, 6, 20, 3),
    (Operation::RuleCompile, 6, 16, 2),
];

pub(crate) struct OperationLimits(BTreeMap<Operation, Gate>);

struct Gate {
    per_actor: u32,
    total: u32,
    state: Mutex<Counters>,
    slots: Semaphore,
}

#[derive(Default)]
struct Counters {
    total: Option<Bucket>,
    actors: BTreeMap<Uuid, u32>,
}

struct Bucket {
    ends: Instant,
    used: u32,
}

impl Default for OperationLimits {
    fn default() -> Self {
        Self(
            POLICIES
                .iter()
                .map(|&(operation, per_actor, total, concurrent)| {
                    (
                        operation,
                        Gate {
                            per_actor,
                            total,
                            state: Mutex::default(),
                            slots: Semaphore::new(concurrent),
                        },
                    )
                })
                .collect(),
        )
    }
}

fn wait_seconds(ends: Instant, now: Instant) -> u64 {
    let remaining = ends.saturating_duration_since(now);
    (remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0)).max(1)
}

pub(crate) struct Admission<'a> {
    gate: &'a Gate,
    _slot: SemaphorePermit<'a>,
}

impl Admission<'_> {
    pub(crate) fn charge(&self, actor: Uuid, units: u32) -> Result<(), ApiError> {
        self.gate.charge(actor, units, Instant::now())
    }
}

impl Gate {
    fn reserve(&self) -> Result<Admission<'_>, ApiError> {
        let slot = self.slots.try_acquire().map_err(|_| {
            ApiError::limited("OPERATION_BUSY", "Operation concurrency limit reached", 1)
        })?;
        Ok(Admission {
            gate: self,
            _slot: slot,
        })
    }

    fn admit(&self, actor: Uuid, units: u32, now: Instant) -> Result<Admission<'_>, ApiError> {
        let admission = self.reserve()?;
        self.charge(actor, units, now)?;
        Ok(admission)
    }

    fn charge(&self, actor: Uuid, units: u32, now: Instant) -> Result<(), ApiError> {
        let mut state = self.state.lock().map_err(|_| ApiError::storage())?;
        // Each class has an independent process window so no per-request map scan is needed.
        if state.total.as_ref().is_none_or(|bucket| now >= bucket.ends) {
            state.total = Some(Bucket {
                ends: now + WINDOW,
                used: 0,
            });
            state.actors.clear();
        }
        let Counters { total, actors } = &mut *state;
        let total = total.as_mut().expect("active operation window");
        let used = actors.get(&actor).copied().unwrap_or_default();
        if (actors.len() >= MAX_ACTORS && !actors.contains_key(&actor))
            || used.saturating_add(units) > self.per_actor
            || total.used.saturating_add(units) > self.total
        {
            return Err(ApiError::limited(
                "OPERATION_RATE_LIMIT",
                "Operation rate limit reached",
                wait_seconds(total.ends, now),
            ));
        }
        total.used += units;
        *actors.entry(actor).or_default() += units;
        Ok(())
    }
}

impl OperationLimits {
    pub(crate) fn reserve(&self, operation: Operation) -> Result<Admission<'_>, ApiError> {
        self.0[&operation].reserve()
    }

    pub(crate) fn admit(
        &self,
        operation: Operation,
        actor: Uuid,
        units: u32,
    ) -> Result<Admission<'_>, ApiError> {
        self.0[&operation].admit(actor, units, Instant::now())
    }
}

pub(crate) async fn archive_body(
    request: axum::extract::Request,
) -> Result<axum::body::Bytes, ApiError> {
    use axum::{extract::FromRequest, http::StatusCode, response::IntoResponse};
    axum::body::Bytes::from_request(request, &())
        .await
        .map_err(|error| {
            if error.into_response().status() == StatusCode::PAYLOAD_TOO_LARGE {
                ApiError::new(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "PAYLOAD_TOO_LARGE",
                    "Request body exceeds the limit",
                )
            } else {
                ApiError::validation()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_budget_is_per_actor_and_process_and_resets() {
        let limits = OperationLimits::default();
        let gate = &limits.0[&Operation::ManualMonitoring];
        let now = Instant::now();
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let third = Uuid::new_v4();
        for actor in [first, second, third] {
            assert!(gate.admit(actor, 50, now).is_ok());
            assert!(gate.admit(actor, 50, now).is_ok());
            assert_eq!(
                gate.admit(actor, 5, now).err().unwrap().code,
                "OPERATION_RATE_LIMIT"
            );
        }
        let rejected = gate
            .admit(Uuid::new_v4(), 5, now + Duration::from_secs(59))
            .err()
            .unwrap();
        assert_eq!(rejected.retry_after, Some(1));
        assert!(gate.admit(first, 5, now + WINDOW).is_ok());
        assert!(limits.admit(Operation::Report, first, 1).is_ok());
    }

    #[test]
    fn concurrency_rejection_does_not_spend_the_rate_budget() {
        let limits = OperationLimits::default();
        let gate = &limits.0[&Operation::AnalyticsRefresh];
        let now = Instant::now();
        let actor = Uuid::new_v4();
        let running = gate.admit(actor, 1, now).unwrap();
        let rejected = gate.admit(actor, 1, now).err().unwrap();
        assert_eq!(rejected.code, "OPERATION_BUSY");
        assert_eq!(rejected.retry_after, Some(1));
        drop(running);
        assert!(gate.admit(actor, 1, now).is_ok());
        assert!(gate.admit(actor, 1, now).is_ok());
        assert_eq!(
            gate.admit(actor, 1, now).err().unwrap().code,
            "OPERATION_RATE_LIMIT"
        );
    }
}
