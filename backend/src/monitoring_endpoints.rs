use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Endpoint {
    pub path: String,
    #[serde(default)]
    pub required: bool,
    pub json_validation: Option<JsonRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JsonRule {
    pointer: String,
    expected: Value,
}

impl JsonRule {
    fn valid(&self) -> bool {
        self.pointer.starts_with('/')
            && self.pointer.len() <= 128
            && !self.pointer.chars().any(char::is_control)
            && self
                .pointer
                .split('~')
                .skip(1)
                .all(|part| part.starts_with(['0', '1']))
            && !self.expected.is_array()
            && !self.expected.is_object()
            && self.expected.to_string().len() <= 256
    }

    pub(crate) fn check(&self, body: &[u8]) -> Result<(), &'static str> {
        let value: Value = serde_json::from_slice(body).map_err(|_| "JSON_INVALID")?;
        let field = value.pointer(&self.pointer).ok_or("JSON_FIELD_MISSING")?;
        if field != &self.expected {
            return Err("JSON_VALUE_MISMATCH");
        }
        Ok(())
    }
}

pub(crate) const MAX_PER_DOMAIN: usize = 3;

pub(crate) fn parse(value: &Value) -> Option<Vec<Endpoint>> {
    let items = value.as_array()?;
    if items.len() > MAX_PER_DOMAIN {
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
                && endpoint
                    .json_validation
                    .as_ref()
                    .is_none_or(JsonRule::valid)
                && paths.insert(path)
        })
        .then_some(endpoints)
}
