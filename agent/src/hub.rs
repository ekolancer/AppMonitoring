//! Bounded v2 transport. No redirects, implicit proxies, insecure TLS, or body-bearing errors.
use crate::spool::PendingEvent;
use futures_util::StreamExt;
use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;
use url::Url;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubErrorKind {
    Configuration,
    Network,
    Unauthorized,
    Rejected,
    Response,
    RuleManifest,
}
#[derive(Clone, Debug)]
pub struct HubError {
    pub kind: HubErrorKind,
    pub status: Option<u16>,
}
impl std::fmt::Display for HubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "hub {:?}{}",
            self.kind,
            self.status
                .map(|s| format!(" (HTTP {s})"))
                .unwrap_or_default()
        )
    }
}
impl std::error::Error for HubError {}
type Result<T> = std::result::Result<T, HubError>;
fn error(kind: HubErrorKind) -> HubError {
    HubError { kind, status: None }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    pub content: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuleManifest {
    pub version: i64,
    pub sha256: String,
    pub rules: Vec<Rule>,
}
impl RuleManifest {
    /// Validate exact published bytes and sorted rule identity before compiler activation.
    pub fn verify(&self) -> Result<()> {
        if self.version < 0
            || self.rules.len() > 256
            || self.sha256.len() != 64
            || !self
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(error(HubErrorKind::RuleManifest));
        }
        let mut previous: Option<&str> = None;
        let mut total = 0usize;
        for rule in &self.rules {
            if rule.name.is_empty()
                || rule.name.len() > 100
                || rule.content.len() > 64 * 1024
                || previous.is_some_and(|name| name >= rule.name.as_str())
            {
                return Err(error(HubErrorKind::RuleManifest));
            }
            total = total.saturating_add(rule.content.len());
            previous = Some(&rule.name);
        }
        if total > 1024 * 1024 {
            return Err(error(HubErrorKind::RuleManifest));
        }
        // Explicit map construction avoids depending on serde_json preserve_order features.
        let mut canonical = String::from("{\"rules\":[");
        for (index, rule) in self.rules.iter().enumerate() {
            if index > 0 {
                canonical.push(',');
            }
            canonical.push_str("{\"content\":");
            canonical.push_str(
                &serde_json::to_string(&rule.content)
                    .map_err(|_| error(HubErrorKind::RuleManifest))?,
            );
            canonical.push_str(",\"name\":");
            canonical.push_str(
                &serde_json::to_string(&rule.name)
                    .map_err(|_| error(HubErrorKind::RuleManifest))?,
            );
            canonical.push('}');
        }
        canonical.push_str("],\"version\":");
        canonical.push_str(&self.version.to_string());
        canonical.push('}');
        let actual = format!("{:x}", Sha256::digest(canonical.as_bytes()));
        if actual != self.sha256 {
            return Err(error(HubErrorKind::RuleManifest));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct DeliveryAck {
    pub event_id: Uuid,
    pub result_id: Uuid,
    pub duplicate: bool,
}
pub struct Hub {
    client: Client,
    endpoint: Url,
    key: String,
}
impl Hub {
    pub fn new(base_url: &str, key: &str, allow_insecure_loopback: bool) -> Result<Self> {
        let mut endpoint = Url::parse(base_url).map_err(|_| error(HubErrorKind::Configuration))?;
        let local = endpoint.host_str().is_some_and(|h| {
            h.parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        });
        if !(endpoint.scheme() == "https"
            || (allow_insecure_loopback && local && endpoint.scheme() == "http"))
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || key.is_empty()
            || key.len() > 512
            || !key.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(error(HubErrorKind::Configuration));
        }
        let prefix = endpoint.path().trim_end_matches('/');
        endpoint.set_path(&format!("{prefix}/v2/webshield/"));
        let client = Client::builder()
            .https_only(endpoint.scheme() == "https")
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .pool_max_idle_per_host(0)
            .user_agent("App-Mon-WebShield/0.1.0")
            .build()
            .map_err(|_| error(HubErrorKind::Configuration))?;
        Ok(Self {
            client,
            endpoint,
            key: key.into(),
        })
    }
    fn url(&self, path: &str) -> Result<Url> {
        self.endpoint
            .join(path)
            .map_err(|_| error(HubErrorKind::Configuration))
    }
    fn request(&self, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder> {
        Ok(self
            .client
            .request(method, self.url(path)?)
            .header("x-api-key", &self.key))
    }
    async fn bounded_json(response: Response, cap: usize) -> Result<Value> {
        if response.content_length().is_some_and(|n| n > cap as u64) {
            return Err(error(HubErrorKind::Response));
        }
        let mut stream = response.bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| error(HubErrorKind::Network))?;
            if bytes.len().saturating_add(chunk.len()) > cap {
                return Err(error(HubErrorKind::Response));
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| error(HubErrorKind::Response))
    }
    fn check_status(status: StatusCode) -> Result<()> {
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(HubError {
                kind: HubErrorKind::Unauthorized,
                status: Some(status.as_u16()),
            });
        }
        if !status.is_success() {
            return Err(HubError {
                kind: HubErrorKind::Rejected,
                status: Some(status.as_u16()),
            });
        }
        Ok(())
    }
    pub async fn heartbeat(&self, payload: &Value) -> Result<()> {
        let response = self
            .request(reqwest::Method::POST, "agents/heartbeat")?
            .json(payload)
            .send()
            .await
            .map_err(|_| error(HubErrorKind::Network))?;
        let status = response.status();
        Self::check_status(status)?;
        if status != StatusCode::OK {
            return Err(error(HubErrorKind::Response));
        }
        let value = Self::bounded_json(response, 64 * 1024).await?;
        if value["status"] != "ok" {
            return Err(error(HubErrorKind::Response));
        }
        Ok(())
    }
    pub async fn send_event(&self, event: &PendingEvent) -> Result<DeliveryAck> {
        let response = self
            .request(reqwest::Method::POST, "results")?
            .json(&event.payload)
            .send()
            .await
            .map_err(|_| error(HubErrorKind::Network))?;
        let status = response.status();
        Self::check_status(status)?;
        let value = Self::bounded_json(response, 64 * 1024).await?;
        Self::validate_ack(status.as_u16(), &value, event.event_id)
    }
    pub fn validate_ack(status: u16, value: &Value, expected: Uuid) -> Result<DeliveryAck> {
        let event_id = value["event_id"]
            .as_str()
            .and_then(|s| Uuid::parse_str(s).ok());
        let result_id = value["result_id"]
            .as_str()
            .and_then(|s| Uuid::parse_str(s).ok())
            .filter(|id| !id.is_nil());
        if event_id != Some(expected)
            || result_id.is_none()
            || !matches!(
                (status, value["status"].as_str()),
                (201, Some("stored")) | (200, Some("duplicate"))
            )
        {
            return Err(error(HubErrorKind::Response));
        }
        Ok(DeliveryAck {
            event_id: expected,
            result_id: result_id.unwrap(),
            duplicate: status == 200,
        })
    }
    pub async fn fetch_rules(
        &self,
        current_version: i64,
        etag: Option<&str>,
    ) -> Result<Option<RuleManifest>> {
        if current_version < 0 {
            return Err(error(HubErrorKind::Configuration));
        }
        let mut request = self
            .request(reqwest::Method::GET, "rules/sync")?
            .query(&[("version", current_version)]);
        if let Some(etag) = etag {
            if etag.len() > 70 {
                return Err(error(HubErrorKind::Configuration));
            }
            request = request.header("if-none-match", etag);
        }
        let response = request
            .send()
            .await
            .map_err(|_| error(HubErrorKind::Network))?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return if etag.is_some() {
                Ok(None)
            } else {
                Err(error(HubErrorKind::Response))
            };
        }
        Self::check_status(response.status())?;
        if response.status() != StatusCode::OK {
            return Err(error(HubErrorKind::Response));
        }
        let value = Self::bounded_json(response, 8 * 1024 * 1024).await?;
        let manifest: RuleManifest =
            serde_json::from_value(value).map_err(|_| error(HubErrorKind::RuleManifest))?;
        manifest.verify()?;
        if manifest.version < current_version {
            return Err(error(HubErrorKind::RuleManifest));
        }
        Ok(Some(manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn receipt_requires_exact_identity_and_commit_status() {
        let event = Uuid::new_v4();
        let result = Uuid::new_v4();
        let stored = json!({"event_id":event,"result_id":result,"status":"stored"});
        assert!(Hub::validate_ack(201, &stored, event).is_ok());
        assert!(Hub::validate_ack(202, &stored, event).is_err());
        assert!(Hub::validate_ack(200, &stored, event).is_err());
        assert!(Hub::validate_ack(201, &stored, Uuid::new_v4()).is_err());
        let duplicate = json!({"event_id":event,"result_id":result,"status":"duplicate"});
        assert!(Hub::validate_ack(200, &duplicate, event).unwrap().duplicate);
        assert!(Hub::validate_ack(201, &duplicate, event).is_err());
    }
    #[test]
    fn manifest_exact_bytes_and_order() {
        let rules = vec![Rule {
            name: "a".into(),
            content: "rule Café { condition: true }\n".into(),
        }];
        let digest = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&json!({"rules":[{"content":rules[0].content,"name":rules[0].name}],"version":3})).unwrap())
        );
        let mut manifest = RuleManifest {
            version: 3,
            sha256: digest,
            rules,
        };
        manifest.verify().unwrap();
        manifest.rules[0].content.push('\n');
        assert!(manifest.verify().is_err());
        manifest.rules.push(manifest.rules[0].clone());
        assert!(manifest.verify().is_err());
    }
    #[test]
    fn transport_does_not_allow_insecure_remote_or_secret_urls() {
        assert!(Hub::new("http://example.com/api", "key", true).is_err());
        assert!(Hub::new("http://localhost/api", "key", true).is_err());
        assert!(Hub::new("http://127.0.0.1:8223", "key", false).is_err());
        assert!(Hub::new("https://user:secret@example.com/api", "key", false).is_err());
        assert!(Hub::new("https://example.com/api?token=secret", "key", false).is_err());
        assert!(Hub::new("https://example.com/api", "key", false).is_ok());
        assert_eq!(
            Hub::new("http://127.0.0.1:8223/api", "key", true)
                .unwrap()
                .url("results")
                .unwrap()
                .path(),
            "/api/v2/webshield/results"
        );
    }
    fn serve_once(status: &str, body: &str, extra: &str) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n{extra}\r\n{body}",
            body.len()
        );
        let task = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut bytes = [0u8; 8192];
            let mut count = 0;
            while !bytes[..count].windows(4).any(|w| w == b"\r\n\r\n") {
                assert!(count < bytes.len(), "fixture request headers exceed budget");
                match stream.read(&mut bytes[count..]) {
                    Ok(0) => panic!("fixture request ended before headers"),
                    Ok(n) => count += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => panic!("fixture request read failed: {e}"),
                }
            }
            let request = String::from_utf8_lossy(&bytes[..count]);
            assert!(request.contains("/v2/webshield/"));
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("x-api-key: fixture-key")
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        (format!("http://{address}"), task)
    }
    #[tokio::test]
    async fn real_http_commit_duplicate_redirect_and_revoke() {
        let event = PendingEvent {
            event_id: Uuid::new_v4(),
            payload: json!({"fixture":true}),
        };
        for (status, label, duplicate) in [
            ("201 Created", "stored", false),
            ("200 OK", "duplicate", true),
        ] {
            let body = json!({"event_id":event.event_id,"result_id":Uuid::new_v4(),"status":label})
                .to_string();
            let (url, server) = serve_once(status, &body, "");
            let ack = Hub::new(&url, "fixture-key", true)
                .unwrap()
                .send_event(&event)
                .await
                .unwrap();
            assert_eq!(ack.event_id, event.event_id);
            assert_eq!(ack.duplicate, duplicate);
            server.join().unwrap();
        }
        let (url, server) = serve_once("401 Unauthorized", "{\"api_key\":\"never reflect\"}", "");
        let error = Hub::new(&url, "fixture-key", true)
            .unwrap()
            .send_event(&event)
            .await
            .unwrap_err();
        assert_eq!(error.kind, HubErrorKind::Unauthorized);
        assert!(!error.to_string().contains("never reflect"));
        server.join().unwrap();
        let (url, server) = serve_once(
            "302 Found",
            "",
            "Location: https://example.invalid/credential-theft\r\n",
        );
        assert_eq!(
            Hub::new(&url, "fixture-key", true)
                .unwrap()
                .send_event(&event)
                .await
                .unwrap_err()
                .status,
            Some(302)
        );
        server.join().unwrap();
    }
    #[tokio::test]
    async fn oversized_and_wrong_identity_receipts_do_not_ack() {
        let event = PendingEvent {
            event_id: Uuid::new_v4(),
            payload: json!({"fixture":true}),
        };
        let body = json!({"event_id":Uuid::new_v4(),"result_id":Uuid::new_v4(),"status":"stored"})
            .to_string();
        let (url, server) = serve_once("201 Created", &body, "");
        assert!(
            Hub::new(&url, "fixture-key", true)
                .unwrap()
                .send_event(&event)
                .await
                .is_err()
        );
        server.join().unwrap();
        let (url, server) = serve_once("201 Created", &" ".repeat(65537), "");
        assert!(
            Hub::new(&url, "fixture-key", true)
                .unwrap()
                .send_event(&event)
                .await
                .is_err()
        );
        server.join().unwrap();
    }
}
