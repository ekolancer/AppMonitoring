use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const WINDOW: usize = 7;
const MIN_SAMPLES: usize = 3;
const MIN_DELTA_BYTES: u64 = 128;

#[derive(Deserialize, Serialize)]
struct Baseline {
    generation: i64,
    samples: Vec<u64>,
}

pub(crate) fn observe(
    generation: i64,
    previous: Option<Value>,
    result: &Value,
) -> Option<(Value, Value)> {
    let http = &result["http"];
    let size = http["response_size_actual_bytes"].as_u64()?;
    let status = http["status_code"].as_u64()?;
    if !(200..300).contains(&status)
        || size > crate::network::BODY_CAP as u64
        || result["evidence"]["body_truncated"].as_bool() != Some(false)
    {
        return None;
    }
    let mut state = previous
        .and_then(|state| serde_json::from_value::<Baseline>(state).ok())
        .filter(|state| {
            state.generation == generation
                && state.samples.len() <= WINDOW
                && state
                    .samples
                    .iter()
                    .all(|&sample| sample <= crate::network::BODY_CAP as u64)
        })
        .unwrap_or(Baseline {
            generation,
            samples: Vec::new(),
        });
    let comparison = if state.samples.len() < MIN_SAMPLES {
        json!({"status":"warming_up","sample_count":state.samples.len()+1})
    } else {
        let mut sorted = state.samples.clone();
        sorted.sort_unstable();
        let median = (sorted[(sorted.len() - 1) / 2] + sorted[sorted.len() / 2]) / 2;
        let delta = size.abs_diff(median);
        let status = if delta < MIN_DELTA_BYTES || delta * 2 < median {
            "stable"
        } else if size > median {
            "increased"
        } else {
            "decreased"
        };
        json!({
            "status":status,
            "baseline_bytes":median,
            "delta_bytes":size as i64 - median as i64,
            "sample_count":state.samples.len(),
        })
    };
    if state.samples.len() == WINDOW {
        state.samples.remove(0);
    }
    state.samples.push(size);
    Some((json!(state), comparison))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_to_prior_complete_sizes_and_relearns_after_generation_changes() {
        let sample = |bytes| {
            json!({"http":{"status_code":200,"response_size_actual_bytes":bytes},
            "evidence":{"body_truncated":false}})
        };
        let mut previous = None;
        for (bytes, expected, baseline_bytes) in [
            (1024, "warming_up", None),
            (1024, "warming_up", None),
            (1024, "warming_up", None),
            (1535, "stable", Some(1024)),
            (1536, "increased", Some(1024)),
            (512, "decreased", Some(1024)),
        ] {
            let (next, comparison) = observe(1, previous, &sample(bytes)).unwrap();
            assert_eq!(comparison["status"], expected);
            assert_eq!(comparison["baseline_bytes"].as_u64(), baseline_bytes);
            previous = Some(next);
        }
        let mut partial = sample(4096);
        partial["evidence"]["body_truncated"] = json!(true);
        assert!(observe(1, previous.clone(), &partial).is_none());
        let legacy = json!({"http":{"status_code":200,"response_size_bytes":256},"evidence":{"body_truncated":false}});
        assert!(observe(1, previous.clone(), &legacy).is_none());
        let mut error = sample(4096);
        error["http"]["status_code"] = json!(500);
        assert!(observe(1, previous.clone(), &error).is_none());
        let (_, comparison) = observe(2, previous, &sample(4096)).unwrap();
        assert_eq!(comparison, json!({"status":"warming_up","sample_count":1}));
    }

    #[test]
    fn uses_absolute_floor_on_empty_bodies_and_bounds_the_window() {
        let mut previous = None;
        for _ in 0..10 {
            let zero = json!({"http":{"status_code":204,"response_size_actual_bytes":0},"evidence":{"body_truncated":false}});
            previous = Some(observe(1, previous, &zero).unwrap().0);
        }
        let sample = |bytes| json!({"http":{"status_code":200,"response_size_actual_bytes":bytes},"evidence":{"body_truncated":false}});
        let (_, below) = observe(1, previous.clone(), &sample(127)).unwrap();
        let (next, above) = observe(1, previous, &sample(128)).unwrap();
        assert_eq!(below["status"], "stable");
        assert_eq!(above["status"], "increased");
        assert_eq!(above["baseline_bytes"], 0);
        assert_eq!(next["samples"].as_array().unwrap().len(), WINDOW);
    }
}
