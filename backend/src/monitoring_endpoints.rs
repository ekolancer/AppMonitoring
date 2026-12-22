use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Endpoint {
    pub path: String,
    #[serde(default)]
    pub required: bool,
}

pub(crate) fn parse(value: &Value) -> Option<Vec<Endpoint>> {
    let items = value.as_array()?;
    if items.len() > 3 {
        return None;
    }
    let endpoints: Vec<Endpoint> = serde_json::from_value(value.clone()).ok()?;
    let mut paths = BTreeSet::new();
    endpoints
        .iter()
        .all(|endpoint| {
            let path = endpoint.path.as_str();
            path.starts_with('/')
                && (2..=160).contains(&path.len())
                && !path.contains("//")
                && !path.split('/').any(|segment| matches!(segment, "." | ".."))
                && path
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte))
                && paths.insert(path)
        })
        .then_some(endpoints)
}
