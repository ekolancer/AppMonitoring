use app_mon_backend::config::SecuritySettings;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::BTreeMap;
fn settings() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("JWT_SIGNING_KEYS_JSON".into(), serde_json::json!({"current":STANDARD.encode([17;32]),"previous":STANDARD.encode([18;32])}).to_string()),
        ("JWT_ACTIVE_KID".into(),"current".into()),
        ("CONFIG_MASTER_KEY_B64".into(), STANDARD.encode([19;32])),
        ("CONFIG_MASTER_KEY_ID".into(),"test-master".into()),
    ])
}
#[test]
fn server_requires_separate_valid_keys_and_gates_argon2_activation() {
    assert!(SecuritySettings::parse(|_| None).is_err());
    let mut values = settings();
    assert!(
        !SecuritySettings::parse(|key| values.get(key).cloned())
            .unwrap()
            .auth
            .argon2_enabled
    );
    values.insert("CONFIG_MASTER_KEY_B64".into(), STANDARD.encode([17; 32]));
    assert!(SecuritySettings::parse(|key| values.get(key).cloned()).is_err());
    values = settings();
    values.insert("JWT_ACTIVE_KID".into(), "missing".into());
    assert!(SecuritySettings::parse(|key| values.get(key).cloned()).is_err());
    values = settings();
    values.insert("PASSWORD_HASH_POLICY".into(), "argon2id".into());
    assert!(SecuritySettings::parse(|key| values.get(key).cloned()).is_err());
    values.insert("ROLLBACK_WINDOW_CLOSED".into(), "true".into());
    assert!(
        SecuritySettings::parse(|key| values.get(key).cloned())
            .unwrap()
            .auth
            .argon2_enabled
    );
}
