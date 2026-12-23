use chrono::{DateTime, TimeDelta, Utc};

const MAX_TRANSITIONS: usize = 10_000;

pub(crate) struct Window {
    pub transitions: Vec<DateTime<Utc>>,
    pub unstable: bool,
}

impl Window {
    pub fn observe(
        &mut self,
        at: DateTime<Utc>,
        changed: bool,
        duration: TimeDelta,
        threshold: usize,
    ) {
        let cutoff = at - duration;
        self.transitions
            .retain(|transition| *transition > cutoff && *transition <= at);

        if changed {
            if self.transitions.len() == MAX_TRANSITIONS {
                self.transitions.remove(0);
            }
            self.transitions.push(at);
        } else if self.transitions.is_empty() {
            self.unstable = false;
        }

        self.unstable |= self.transitions.len() >= threshold.clamp(2, MAX_TRANSITIONS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_window_counts_across_the_first_bucket_and_holds_until_quiet() {
        let start = DateTime::UNIX_EPOCH;
        let mut state = Window {
            transitions: Vec::new(),
            unstable: false,
        };
        for (minute, changed, count, unstable) in [
            (1, true, 1, false),
            (4, true, 2, false),
            (6, true, 2, false),
            (7, true, 3, true),
            (8, true, 4, true),
            (10, false, 3, true),
            (12, false, 1, true),
            (13, false, 0, false),
            (14, true, 1, false),
        ] {
            state.observe(
                start + TimeDelta::minutes(minute),
                changed,
                TimeDelta::minutes(5),
                3,
            );
            assert_eq!(
                (state.transitions.len(), state.unstable),
                (count, unstable),
                "minute {minute}"
            );
        }
    }
}
