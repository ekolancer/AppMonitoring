use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, net::IpAddr};

#[derive(Deserialize, Serialize)]
struct FamilyState {
    baseline: BTreeSet<IpAddr>,
    candidate: Option<BTreeSet<IpAddr>>,
}

impl FamilyState {
    fn observe(&mut self, addresses: BTreeSet<IpAddr>) -> &'static str {
        if self.baseline == addresses {
            self.candidate = None;
            return "unchanged";
        }
        if !self.baseline.is_disjoint(&addresses) {
            self.baseline = addresses;
            self.candidate = None;
            return "rotation";
        }
        if self.candidate.as_ref() == Some(&addresses) {
            self.baseline = addresses;
            self.candidate = None;
            return "changed";
        }
        self.candidate = Some(addresses);
        "pending"
    }
}

#[derive(Deserialize, Serialize)]
struct ComparisonState {
    generation: i64,
    a: FamilyState,
    aaaa: FamilyState,
}

pub(crate) fn compare(
    generation: i64,
    previous: Option<Value>,
    observed: Value,
) -> Option<(Value, Value, Value)> {
    let records: Vec<IpAddr> = serde_json::from_value(observed).ok()?;
    if records.is_empty() || records.len() > 64 {
        return None;
    }
    let (a, aaaa): (BTreeSet<_>, BTreeSet<_>) = records
        .into_iter()
        .map(crate::network::normalize_ip)
        .partition(IpAddr::is_ipv4);
    let counts = (a.len(), aaaa.len());
    let addresses = json!(a.iter().chain(&aaaa).collect::<Vec<_>>());
    let (state, a_status, aaaa_status) = match previous
        .and_then(|state| serde_json::from_value::<ComparisonState>(state).ok())
        .filter(|state| state.generation == generation)
    {
        Some(mut state) => {
            let a_status = state.a.observe(a);
            let aaaa_status = state.aaaa.observe(aaaa);
            (state, a_status, aaaa_status)
        }
        None => (
            ComparisonState {
                generation,
                a: FamilyState {
                    baseline: a,
                    candidate: None,
                },
                aaaa: FamilyState {
                    baseline: aaaa,
                    candidate: None,
                },
            },
            "baseline",
            "baseline",
        ),
    };
    Some((
        json!(state),
        addresses,
        json!({
            "a":{"status":a_status,"count":counts.0},
            "aaaa":{"status":aaaa_status,"count":counts.1},
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_duplicates_and_ipv4_mapped_addresses_do_not_change_the_set() {
        let (state, addresses, initial) =
            compare(1, None, json!(["8.8.8.8", "1.1.1.1", "2001:4860::8888"])).unwrap();
        assert_eq!(initial["a"]["status"], "baseline");
        let (_, reordered, observation) = compare(
            1,
            Some(state),
            json!(["2001:4860::8888", "::ffff:1.1.1.1", "8.8.8.8", "8.8.8.8"]),
        )
        .unwrap();
        assert_eq!(addresses, reordered);
        assert_eq!(observation["a"], json!({"status":"unchanged","count":2}));
        assert_eq!(observation["aaaa"], json!({"status":"unchanged","count":1}));
    }

    #[test]
    fn rotation_does_not_promote_an_unconfirmed_disjoint_set() {
        let (mut state, _, _) =
            compare(1, None, json!(["8.8.8.8", "1.1.1.1", "2001:4860::8888"])).unwrap();
        for (addresses, a_status, aaaa_status) in [
            (
                json!(["8.8.8.8", "9.9.9.9", "2001:4860::8888"]),
                "rotation",
                "unchanged",
            ),
            (
                json!(["1.0.0.1", "2001:4860::8888"]),
                "pending",
                "unchanged",
            ),
            (
                json!(["9.9.9.9", "8.8.8.8", "2001:4860::8888"]),
                "unchanged",
                "unchanged",
            ),
            (json!(["1.0.0.1"]), "pending", "pending"),
            (json!(["1.0.0.1"]), "changed", "changed"),
        ] {
            let (next, _, result) = compare(1, Some(state), addresses).unwrap();
            assert_eq!(result["a"]["status"], a_status);
            assert_eq!(result["aaaa"]["status"], aaaa_status);
            state = next;
        }
        let (_, _, result) = compare(2, Some(state), json!(["1.0.0.1"])).unwrap();
        assert_eq!(result["a"]["status"], "baseline");
        assert!(compare(2, None, json!([])).is_none());
        assert!(compare(2, None, json!(["invalid-address"])).is_none());
    }
}
