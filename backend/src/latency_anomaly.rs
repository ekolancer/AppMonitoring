use serde_json::Value;

pub(crate) struct Decision {
    pub(crate) median_ms: f64,
    pub(crate) mad_ms: Option<f64>,
    pub(crate) threshold_ms: f64,
    pub(crate) triggered: bool,
}

pub(crate) fn minimum_samples(window: usize) -> usize {
    3.max(window / 2)
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        values[middle - 1] / 2.0 + values[middle] / 2.0
    } else {
        values[middle]
    }
}

pub(crate) fn evaluate(
    value: f64,
    baseline: &[f64],
    window: usize,
    settings: &Value,
) -> Option<Decision> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let mut values: Vec<_> = baseline
        .iter()
        .copied()
        .filter(|sample| sample.is_finite() && *sample >= 0.0)
        .collect();
    if values.len() < minimum_samples(window) {
        return None;
    }

    let median_ms = median(&mut values);
    let multiplier = settings["latency_spike_multiplier"].as_f64().unwrap_or(3.0);
    let mut threshold_ms = median_ms * multiplier;
    let mut triggered = median_ms > 0.0 && value > threshold_ms;
    let mut mad_ms = None;
    if settings["latency_anomaly_method"].as_str() != Some("multiplier") {
        for sample in &mut values {
            *sample = (*sample - median_ms).abs();
        }
        let mad = median(&mut values);
        mad_ms = Some(mad);
        if mad > 0.0 {
            let scale = 1.4826 * mad;
            let k = settings["latency_mad_k"].as_f64().unwrap_or(3.5);
            threshold_ms = median_ms + k * scale;
            triggered = (value - median_ms) / scale > k;
        }
        let floor = settings["latency_min_floor_ms"].as_f64().unwrap_or(150.0);
        threshold_ms = threshold_ms.max(floor);
        triggered &= value >= floor && value > median_ms;
    }
    Some(Decision {
        median_ms,
        mad_ms,
        threshold_ms,
        triggered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_measures_false_alarm_rate_and_detects_labeled_spikes() {
        let settings: Value =
            serde_json::from_str(include_str!("configuration-defaults.json")).unwrap();
        let window = settings["latency_baseline_window"].as_u64().unwrap() as usize;
        let threshold = settings["latency_anomaly_consecutive"].as_u64().unwrap() as usize;
        let (mut evaluated, mut false_flags, mut false_runs) = (0, 0, 0);
        for center in [100.0, 175.0, 220.0] {
            let mut state = 91_u32;
            let mut baseline = Vec::new();
            let mut streak = 0;
            for index in 0..2000 {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let jitter = f64::from((state >> 16) % 33) - 16.0;
                let value = center + f64::from(index) / 150.0 + jitter;
                if let Some(decision) = evaluate(value, &baseline, window, &settings) {
                    evaluated += 1;
                    streak = if decision.triggered { streak + 1 } else { 0 };
                    false_flags += usize::from(decision.triggered);
                    false_runs += usize::from(streak == threshold);
                }
                baseline.push(value);
                if baseline.len() > window {
                    baseline.remove(0);
                }
            }
        }
        assert_eq!(evaluated, 5985);
        println!(
            "Replay normal: {false_flags}/{evaluated} flags; {false_runs}/{evaluated} consecutive starts"
        );
        assert!(false_flags * 100 <= 2 * evaluated);
        assert!(false_runs * 1000 <= 5 * evaluated);

        let mut clean = vec![
            175.0, 180.0, 170.0, 176.0, 174.0, 173.0, 178.0, 172.0, 175.0, 177.0,
        ];
        for spike in [500.0, 520.0] {
            let decision = evaluate(spike, &clean, window, &settings).unwrap();
            assert!(decision.triggered && decision.mad_ms.unwrap() > 0.0);
            clean.remove(0);
            clean.push(spike);
        }
        let flat = evaluate(500.0, &[100.0; 10], window, &settings).unwrap();
        assert_eq!(flat.mad_ms, Some(0.0));
        assert_eq!(flat.threshold_ms, 300.0);
        assert!(flat.triggered);
        assert!(evaluate(500.0, &[100.0; 4], window, &settings).is_none());
    }
}
