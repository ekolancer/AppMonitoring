use chrono::{DateTime, Utc};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const MAX_SELECTORS: usize = 3;
const MAX_TEXT_BYTES: usize = 4096;

pub(crate) struct Rule {
    pub selector: String,
    compiled: Selector,
}

pub(crate) fn rules(config: &Value) -> Option<Vec<Rule>> {
    let selectors = config.as_array()?;
    if selectors.len() > MAX_SELECTORS {
        return None;
    }
    let mut seen = BTreeSet::new();
    selectors
        .iter()
        .map(|selector| {
            let selector = selector.as_str()?;
            if selector.is_empty()
                || selector.len() > 128
                || !seen.insert(selector)
                || !selector
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b".#_-".contains(&byte))
            {
                return None;
            }
            let compiled = Selector::parse(selector).ok()?;
            Some(Rule {
                selector: selector.to_owned(),
                compiled,
            })
        })
        .collect()
}

impl Rule {
    pub(crate) fn fingerprint(&self, document: &Html) -> Result<String, &'static str> {
        let mut matches = document.select(&self.compiled);
        let element = matches.next().ok_or("missing")?;
        if matches.next().is_some() {
            return Err("ambiguous");
        }
        let mut text = String::new();
        for part in element.text() {
            if text.len() + part.len() > MAX_TEXT_BYTES {
                return Err("too_long");
            }
            text.push_str(part);
        }
        let normalized = crate::html_title::normalize(&text);
        if normalized.is_empty() {
            return Err("empty");
        }
        Ok(format!("{:x}", Sha256::digest(normalized.as_bytes())))
    }
}

#[derive(Deserialize, Serialize, Clone)]
struct ElementState {
    fingerprint: String,
    last_changed_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, Serialize)]
struct State {
    generation: i64,
    elements: Vec<Option<ElementState>>,
}

pub(crate) fn observe(
    generation: i64,
    previous: Option<Value>,
    fingerprints: Value,
    observations: &mut Value,
    observed_at: DateTime<Utc>,
) -> Option<Value> {
    let fingerprints: Vec<Option<String>> = serde_json::from_value(fingerprints).ok()?;
    let observations = observations.as_array_mut()?;
    if fingerprints.len() != observations.len() || fingerprints.len() > MAX_SELECTORS {
        return None;
    }
    let mut state = previous
        .and_then(|state| serde_json::from_value::<State>(state).ok())
        .filter(|state| {
            state.generation == generation && state.elements.len() == fingerprints.len()
        })
        .unwrap_or_else(|| State {
            generation,
            elements: vec![None; fingerprints.len()],
        });
    let mut updated = false;
    for ((entry, observation), fingerprint) in state
        .elements
        .iter_mut()
        .zip(observations)
        .zip(fingerprints)
    {
        let Some(fingerprint) = fingerprint else {
            continue;
        };
        let (status, last_changed_at) = match entry {
            Some(before) if before.fingerprint == fingerprint => {
                ("unchanged", before.last_changed_at)
            }
            Some(_) => ("changed", Some(observed_at)),
            None => ("baseline", None),
        };
        if status != "unchanged" {
            *entry = Some(ElementState {
                fingerprint,
                last_changed_at,
            });
            updated = true;
        }
        observation["status"] = json!(status);
        observation["last_changed_at"] = json!(last_changed_at);
    }
    updated.then(|| json!(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_only_unique_selected_text_with_normalization() {
        let rules = rules(&json!(["#notice", ".status", "footer"])).unwrap();
        let a = Html::parse_document(
            "<h1 id=notice>Cafe&#x301;&nbsp; &amp; Status</h1><p>dynamic 1</p>
             <span class=status>ok</span><span class=status>duplicate</span>",
        );
        let b =
            Html::parse_document("<h1 id=notice> Café &amp; <em>Status</em></h1><p>dynamic 2</p>");
        assert_eq!(rules[0].fingerprint(&a), rules[0].fingerprint(&b));
        assert!(rules[0].fingerprint(&a).is_ok());
        assert_eq!(rules[1].fingerprint(&a), Err("ambiguous"));
        assert_eq!(rules[2].fingerprint(&a), Err("missing"));
        let changed = Html::parse_document("<h1 id=notice>New status</h1>");
        assert_ne!(rules[0].fingerprint(&a), rules[0].fingerprint(&changed));
        let oversized = Html::parse_document(&format!("<footer>{}</footer>", "x".repeat(4097)));
        assert_eq!(rules[2].fingerprint(&oversized), Err("too_long"));
        assert_eq!(
            rules[2].fingerprint(&Html::parse_document("<footer>&nbsp;</footer>")),
            Err("empty")
        );
        assert!(super::rules(&json!(["#notice", "#notice"])).is_none());
        assert!(super::rules(&json!(["a[href]"])).is_none());
    }
}
