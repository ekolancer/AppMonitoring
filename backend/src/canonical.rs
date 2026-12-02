use serde_json::Value;

// Dependency feature unification must not change persisted replay identities.
pub(crate) fn bytes(value: &Value) -> Result<Vec<u8>, serde_json::Error> {
    let mut value = value.clone();
    value.sort_all_objects();
    serde_json::to_vec(&value)
}

#[cfg(test)]
mod tests {
    #[test]
    fn protocol_bytes_are_sorted_recursively() {
        let a = serde_json::from_str(r#"{"z":[{"name":"É","content":"text\n"}],"a":1}"#).unwrap();
        let b = serde_json::from_str(r#"{"a":1,"z":[{"content":"text\n","name":"É"}]}"#).unwrap();
        assert_eq!(super::bytes(&a).unwrap(), super::bytes(&b).unwrap());
        assert_eq!(
            String::from_utf8(super::bytes(&a).unwrap()).unwrap(),
            "{\"a\":1,\"z\":[{\"content\":\"text\\n\",\"name\":\"É\"}]}"
        );
    }
}
