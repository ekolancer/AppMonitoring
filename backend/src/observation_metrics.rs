use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
const BOUNDS_US: [u64; 18] = [
    1_000,
    5_000,
    10_000,
    25_000,
    50_000,
    100_000,
    250_000,
    500_000,
    1_000_000,
    2_500_000,
    5_000_000,
    10_000_000,
    20_000_000,
    30_000_000,
    60_000_000,
    120_000_000,
    300_000_000,
    900_000_000,
];
#[derive(Default)]
pub struct Durations {
    buckets: [AtomicU64; BOUNDS_US.len()],
    count: AtomicU64,
    sum_us: AtomicU64,
}
impl Durations {
    pub fn record(&self, d: Duration) {
        let us = d.as_micros().min(u64::MAX as u128) as u64;
        self.count.fetch_add(1, Ordering::Relaxed);
        self.sum_us.fetch_add(us, Ordering::Relaxed);
        for (i, b) in BOUNDS_US.iter().enumerate() {
            if us <= *b {
                self.buckets[i].fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    pub fn encode(&self, name: &str, outcome: &str) -> String {
        let mut text = String::new();
        for (i, b) in BOUNDS_US.iter().enumerate() {
            text += &format!(
                "{name}_bucket{{outcome=\"{outcome}\",le=\"{}\"}} {}\n",
                *b as f64 / 1_000_000.,
                self.buckets[i].load(Ordering::Relaxed)
            );
        }
        text += &format!(
            "{name}_bucket{{outcome=\"{outcome}\",le=\"+Inf\"}} {}\n{name}_count{{outcome=\"{outcome}\"}} {}\n{name}_sum{{outcome=\"{outcome}\"}} {}\n",
            self.count.load(Ordering::Relaxed),
            self.count.load(Ordering::Relaxed),
            self.sum_us.load(Ordering::Relaxed) as f64 / 1_000_000.
        );
        text
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn durations_are_cumulative_and_keep_count() {
        let h = Durations::default();
        h.record(Duration::from_millis(200));
        h.record(Duration::from_secs(6));
        let s = h.encode("commit", "success");
        assert!(s.contains("le=\"0.25\"} 1"));
        assert!(s.contains("le=\"5\"} 1"));
        assert!(s.contains("le=\"+Inf\"} 2"));
        assert!(s.contains("commit_sum{outcome=\"success\"} 6.2"));
    }
}

#[derive(Clone, Copy)]
pub(crate) enum FlowEvent {
    Submitted,
    Replayed,
    Claimed,
    Recovered,
    Failed,
    Online,
    Offline,
    Unknown,
    IncidentOpened,
    IncidentResolved,
}

const FLOW_EVENTS: [(FlowEvent, &str, &str, &str); 10] = [
    (
        FlowEvent::Submitted,
        "monitor_job_events",
        "event",
        "submitted",
    ),
    (
        FlowEvent::Replayed,
        "monitor_job_events",
        "event",
        "replayed",
    ),
    (FlowEvent::Claimed, "monitor_job_events", "event", "claimed"),
    (
        FlowEvent::Recovered,
        "monitor_job_events",
        "event",
        "recovered",
    ),
    (FlowEvent::Failed, "monitor_job_events", "event", "failed"),
    (
        FlowEvent::Online,
        "monitor_observations",
        "status",
        "online",
    ),
    (
        FlowEvent::Offline,
        "monitor_observations",
        "status",
        "offline",
    ),
    (
        FlowEvent::Unknown,
        "monitor_observations",
        "status",
        "unknown",
    ),
    (
        FlowEvent::IncidentOpened,
        "monitor_incident_transitions",
        "transition",
        "opened",
    ),
    (
        FlowEvent::IncidentResolved,
        "monitor_incident_transitions",
        "transition",
        "resolved",
    ),
];

static FLOW_COUNTS: [AtomicU64; FLOW_EVENTS.len()] =
    [const { AtomicU64::new(0) }; FLOW_EVENTS.len()];

impl FlowEvent {
    pub(crate) fn record(self) {
        FLOW_COUNTS[self as usize].fetch_add(1, Ordering::Relaxed);
    }
}

pub(crate) fn flow_metrics() -> String {
    use std::fmt::Write;
    let mut text = String::new();
    let mut previous = "";
    for (event, name, label, value) in FLOW_EVENTS {
        if previous != name {
            let _ = writeln!(text, "# TYPE app_mon_{name}_total counter");
            previous = name;
        }
        let count = FLOW_COUNTS[event as usize].load(Ordering::Relaxed);
        let _ = writeln!(text, "app_mon_{name}_total{{{label}=\"{value}\"}} {count}");
    }
    text
}
