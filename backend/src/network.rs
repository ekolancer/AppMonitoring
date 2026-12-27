use bytes::Bytes;
use futures_util::TryStreamExt;
use http_body_util::{BodyExt, Empty};
use hyper::{Request, body::Body, client::conn::http1};
use hyper_util::rt::TokioIo;
use ipnet::IpNet;
use rustls::{ClientConfig, RootCertStore, pki_types::ServerName};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, BufReader},
    net::TcpStream,
    sync::Semaphore,
};
use tokio_rustls::TlsConnector;
use tokio_util::{io::StreamReader, sync::CancellationToken};
use url::Url;

pub(crate) const MAX_REDIRECTS: usize = 3;
pub(crate) const BODY_CAP: usize = 1024 * 1024;
const STEP: Duration = Duration::from_secs(5);
const COMPRESSED_ENCODINGS: &str = "gzip, deflate, br, zstd";
const JSON_ENDPOINT_CAP: u64 = 64 * 1024;

enum ResponseProbe<'a> {
    Headers,
    SecurityContent,
    Json(&'a crate::monitoring_endpoints::JsonRule),
}

#[derive(Default, serde::Serialize)]
struct HttpTimings {
    dns_ms: Option<f64>,
    tcp_ms: Option<f64>,
    tls_ms: Option<f64>,
    ttfb_ms: Option<f64>,
    download_ms: Option<f64>,
    total_ms: Option<f64>,
}

fn add_duration(target: &mut Option<f64>, duration: Duration) {
    *target = Some(target.unwrap_or_default() + duration.as_secs_f64() * 1000.0);
}

// Drop also captures elapsed work when the outer deadline cancels an in-flight stage.
struct StageTimer<'a> {
    started: Instant,
    target: Option<&'a mut Option<f64>>,
}

impl<'a> StageTimer<'a> {
    fn new(target: Option<&'a mut Option<f64>>) -> Self {
        Self {
            started: Instant::now(),
            target,
        }
    }
}

impl Drop for StageTimer<'_> {
    fn drop(&mut self) {
        if let Some(target) = self.target.as_deref_mut() {
            add_duration(target, self.started.elapsed());
        }
    }
}

struct FirstByteTimer<'a> {
    started: Instant,
    first_read: Arc<OnceLock<Instant>>,
    target: &'a mut Option<f64>,
}

impl Drop for FirstByteTimer<'_> {
    fn drop(&mut self) {
        if let Some(duration) = self
            .first_read
            .get()
            .and_then(|at| at.checked_duration_since(self.started))
        {
            add_duration(self.target, duration);
        }
    }
}

pub struct NetworkChecker {
    permits: Arc<Semaphore>,
    low: Arc<Semaphore>,
    tls: Arc<ClientConfig>,
    #[cfg(test)]
    fixture: Option<(Vec<IpAddr>, SocketAddr)>,
    #[cfg(test)]
    fixture_lookups: Arc<AtomicUsize>,
    #[cfg(test)]
    fixture_rebind: bool,
    #[cfg(test)]
    fixture_http: Option<SocketAddr>,
    #[cfg(test)]
    fixture_connect_failures: AtomicUsize,
}
impl Default for NetworkChecker {
    fn default() -> Self {
        Self::new()
    }
}
impl NetworkChecker {
    pub fn new() -> Self {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .expect("supported TLS versions")
                .with_root_certificates(roots)
                .with_no_client_auth();
        Self {
            permits: Arc::new(Semaphore::new(16)),
            low: Arc::new(Semaphore::new(4)),
            tls: Arc::new(tls),
            #[cfg(test)]
            fixture: None,
            #[cfg(test)]
            fixture_lookups: Arc::new(AtomicUsize::new(0)),
            #[cfg(test)]
            fixture_rebind: false,
            #[cfg(test)]
            fixture_http: None,
            #[cfg(test)]
            fixture_connect_failures: AtomicUsize::new(0),
        }
    }
    #[cfg(test)]
    pub(crate) fn with_pilot_ca(der: Vec<u8>) -> Self {
        assert!(!der.is_empty() && der.len() <= 65536, "pilot CA size");
        let mut roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        roots
            .add(rustls::pki_types::CertificateDer::from(der))
            .expect("valid pilot CA");
        let tls =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth();
        let mut checker = Self::new();
        checker.tls = Arc::new(tls);
        checker
    }
    pub async fn check(
        &self,
        host: &str,
        policy: &Value,
        timeout: Duration,
        tls_port: u16,
        cancel: CancellationToken,
    ) -> Value {
        self.check_priority(host, policy, timeout, tls_port, cancel, true)
            .await
    }
    pub async fn check_priority(
        &self,
        host: &str,
        policy: &Value,
        timeout: Duration,
        tls_port: u16,
        cancel: CancellationToken,
        low: bool,
    ) -> Value {
        let started = Instant::now();
        let mut result = empty_result(host);
        let mut timings = HttpTimings::default();
        let timeout = timeout.min(Duration::from_secs(20));
        let mut endpoint_scheme = "https";
        let work = async {
            let _low = if low {
                Some(self.low.acquire().await.map_err(|_| "CANCELLED")?)
            } else {
                None
            };
            let url = endpoint_url(host, "https", 443)?;
            let mut fetched = self.fetch(url, policy, &mut result, &mut timings).await;
            if let Err(code) = fetched
                && (policy["allow_http_fallback"].as_bool() == Some(true)
                    || domain_suffix_allowed(host, policy))
                && [
                    "CONNECT_FAILED",
                    "CONNECT_TIMEOUT",
                    "TLS_VERIFICATION_FAILED",
                    "TLS_TIMEOUT",
                ]
                .contains(&code)
            {
                endpoint_scheme = "http";
                let fallback = endpoint_url(host, "http", 80)?;
                result["http"]["note"] = json!("Administrator-authorized HTTP fallback");
                fetched = self
                    .fetch(fallback, policy, &mut result, &mut timings)
                    .await;
            }
            if tls_port != 443 && !matches!(fetched, Err("TARGET_NOT_ALLOWED" | "INVALID_TARGET")) {
                let url = endpoint_url(host, "https", tls_port)?;
                match self.probe_tls(&url, policy).await {
                    Ok(metadata) => result["ssl"] = metadata,
                    Err(code) => {
                        result["ssl"] = empty_result("")["ssl"].clone();
                        result["ssl"]["error"] = json!(code);
                        result["evidence"]["ssl_error_code"] = json!(code);
                        result["evidence"]["ssl_failure_stage"] = json!(stage(code));
                    }
                }
            }
            fetched?;
            Ok::<(), &'static str>(())
        };
        let outcome = tokio::select! {
            _ = cancel.cancelled() => Err("CANCELLED"),
            value = tokio::time::timeout(timeout,work) => value.unwrap_or(Err("DEADLINE_EXCEEDED")),
        };
        if let Err(code) = outcome {
            result["evidence"]["failure_stage"] = json!(stage(code));
            result["evidence"]["error_code"] = json!(code);
            if matches!(code, "CANCELLED" | "DEADLINE_EXCEEDED")
                && result["http"]["status_code"].is_number()
                && result["http"]["response_size_actual_bytes"].is_null()
            {
                result["evidence"]["body_truncated"] = json!(true);
            }
            result["http"]["error"] = json!(code);
            if matches!(
                code,
                "TARGET_NOT_ALLOWED"
                    | "INVALID_TARGET"
                    | "HTTPS_DOWNGRADE_DENIED"
                    | "REDIRECT_LOOP"
                    | "REDIRECT_LIMIT"
                    | "INVALID_REDIRECT"
            ) {
                result["http"]["online"] = json!(false);
            }
            if tls_port == 443 && code.starts_with("TLS") {
                result["ssl"]["error"] = json!(code);
                result["ssl"]["verified"] = json!(false);
            }
        }
        if let Some(endpoints) = crate::monitoring_endpoints::parse(&policy["monitoring_endpoints"])
            && !endpoints.is_empty()
        {
            let origin = endpoint_url(
                host,
                endpoint_scheme,
                if endpoint_scheme == "https" { 443 } else { 80 },
            );
            let mut endpoint_results = Vec::with_capacity(endpoints.len());
            let mut required_failed = false;
            for endpoint in endpoints {
                let started_endpoint = Instant::now();
                let budget = timeout
                    .saturating_sub(started.elapsed())
                    .min(Duration::from_secs(1));
                let (status, code, error) = if outcome.is_err() {
                    ("skipped", None, Some("PRIMARY_CHECK_INCOMPLETE"))
                } else if budget < Duration::from_millis(100) || cancel.is_cancelled() {
                    ("skipped", None, Some("ENDPOINT_BUDGET_EXHAUSTED"))
                } else if let Ok(origin) = &origin {
                    let mut url = origin.clone();
                    url.set_path(&endpoint.path);
                    tokio::select! {
                        _ = cancel.cancelled() => ("skipped", None, Some("CANCELLED")),
                        observed = tokio::time::timeout(budget, self.security_fetch_inner(
                            url, policy, endpoint.json_validation.as_ref().map_or(ResponseProbe::Headers, ResponseProbe::Json)
                        )) => {
                            match observed {
                                Ok(Ok((response, validation_error))) => {
                                    let code = response["status_code"].as_u64();
                                    let error = validation_error.or_else(|| {
                                        (!code.is_some_and(|code| (200..300).contains(&code)))
                                            .then_some("HTTP_STATUS_UNEXPECTED")
                                    });
                                    (if error.is_none() { "passed" } else { "failed" }, code, error)
                                }
                                Ok(Err(error)) => ("failed", None, Some(error)),
                                Err(_) if budget < Duration::from_secs(1) => ("skipped", None, Some("ENDPOINT_BUDGET_EXHAUSTED")),
                                Err(_) => ("failed", None, Some("ENDPOINT_TIMEOUT")),
                            }
                        }
                    }
                } else {
                    ("skipped", None, Some("INVALID_TARGET"))
                };
                required_failed |= endpoint.required && status == "failed";
                endpoint_results.push(json!({
                    "path": endpoint.path,"required": endpoint.required,"status": status,
                    "json_checked": endpoint.json_validation.is_some() && status != "skipped"
                        && code.is_some_and(|code| (200..300).contains(&code)),
                    "status_code": code,"error": error,
                    "duration_ms": (status != "skipped").then(|| started_endpoint.elapsed().as_secs_f64() * 1000.0),
                }));
            }
            result["endpoints"] = json!(endpoint_results);
            result["http"]["required_endpoint_failed"] = json!(required_failed);
            if required_failed {
                result["http"]["online"] = json!(false);
            }
        }
        let total = started.elapsed().as_secs_f64() * 1000.0;
        timings.total_ms = Some(total);
        result["evidence"]["total_duration_ms"] = json!(total);
        result["evidence"]["timings_ms"] = json!(timings);
        result
    }
    pub async fn admit(
        &self,
        host: &str,
        policy: &Value,
        tls_port: u16,
    ) -> Result<(), &'static str> {
        self.plan(&endpoint_url(host, "https", 443)?, policy)
            .await?;
        if tls_port != 443 {
            self.plan(&endpoint_url(host, "https", tls_port)?, policy)
                .await?;
        }
        Ok(())
    }
    #[cfg(test)]
    pub(crate) async fn test_fixture() -> (Self, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        tests::fixture(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec(),
            true,
            false,
        )
        .await
    }
    #[cfg(test)]
    pub(crate) async fn baseline_fixture(delay: Duration) -> (Self, tokio::task::JoinHandle<()>) {
        let cert = std::fs::read(std::env::var("APPMON_BASELINE_CERT").unwrap()).unwrap();
        let key = std::fs::read(std::env::var("APPMON_BASELINE_KEY").unwrap()).unwrap();
        let (checker, _, task) = tests::fixture_with_identity(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec(),
            true,
            false,
            cert,
            key,
            Some(delay),
        )
        .await;
        (checker, task)
    }
    #[cfg(test)]
    pub(crate) async fn test_dns_failure_fixture()
    -> (Self, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        let (mut checker, requests, task) = Self::test_fixture().await;
        if let Some((answers, _)) = &mut checker.fixture {
            answers.clear();
        }
        (checker, requests, task)
    }
    /// Bounded security probe: no redirects, cookies, authorization or unverified content.
    pub(crate) async fn security_fetch(
        &self,
        url: Url,
        policy: &Value,
    ) -> Result<Value, &'static str> {
        self.security_fetch_inner(url, policy, ResponseProbe::Headers)
            .await
            .map(|(result, _)| result)
    }
    pub(crate) async fn security_content(
        &self,
        url: Url,
        policy: &Value,
    ) -> Result<Value, &'static str> {
        self.security_fetch_inner(url, policy, ResponseProbe::SecurityContent)
            .await
            .map(|(result, _)| result)
    }
    async fn security_fetch_inner(
        &self,
        url: Url,
        policy: &Value,
        mode: ResponseProbe<'_>,
    ) -> Result<(Value, Option<&'static str>), &'static str> {
        let work = async {
            let accept_encoding = if matches!(mode, ResponseProbe::Json(_)) {
                "identity"
            } else {
                COMPRESSED_ENCODINGS
            };
            let _low = self.low.acquire().await.map_err(|_| "CANCELLED")?;
            let plan = self.plan(&url, policy).await?;
            let _permit = self.permits.acquire().await.map_err(|_| "CANCELLED")?;
            let tcp = self.dial(plan.address).await?;
            let (response, _guard) = if url.scheme() == "https" {
                let name = ServerName::try_from(plan.host.clone()).map_err(|_| "INVALID_TARGET")?;
                let tls = tokio::time::timeout(
                    STEP,
                    TlsConnector::from(self.tls.clone()).connect(name, tcp),
                )
                .await
                .map_err(|_| "TLS_TIMEOUT")?
                .map_err(|_| "TLS_VERIFICATION_FAILED")?;
                request(tls, &url, None, accept_encoding).await?
            } else {
                request(tcp, &url, None, accept_encoding).await?
            };
            let status = response.status().as_u16();
            if let ResponseProbe::Json(rule) = mode {
                let error = if response.status().is_success() {
                    validate_endpoint_json(response, rule).await.err()
                } else {
                    None
                };
                return Ok((json!({"status_code":status}), error));
            }
            let content = matches!(mode, ResponseProbe::SecurityContent);
            let mut headers = serde_json::Map::new();
            for name in [
                "strict-transport-security",
                "content-security-policy",
                "x-frame-options",
                "x-content-type-options",
                "referrer-policy",
                "permissions-policy",
                "x-xss-protection",
                "server",
                "x-powered-by",
                "content-type",
            ] {
                if let Some(value) = response.headers().get(name).and_then(|v| v.to_str().ok()) {
                    headers.insert(
                        name.into(),
                        json!(
                            value
                                .chars()
                                .filter(|c| !c.is_control())
                                .take(2048)
                                .collect::<String>()
                        ),
                    );
                }
            }
            let encoded = response
                .headers()
                .get("content-encoding")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("identity")
                .to_owned();
            let mut body = Vec::new();
            let mut truncated = false;
            if content && (encoded == "identity" || encoded.is_empty()) {
                let stream = response
                    .into_body()
                    .into_data_stream()
                    .map_err(io::Error::other);
                let mut reader = StreamReader::new(Box::pin(stream)).take(65537);
                reader
                    .read_to_end(&mut body)
                    .await
                    .map_err(|_| "BODY_READ_FAILED")?;
                truncated = body.len() > 65536;
                body.truncate(65536);
            } else {
                drop(response);
                if content {
                    truncated = true;
                }
            }
            Ok((
                json!({"url":sanitize(&url),"status_code":status,"headers":headers,"approved_ip":plan.address.ip().to_string(),"redirect_followed":false,"body_bytes_read":body.len(),"body_encoding":encoded,"body_truncated":truncated,"body":if content{Some(String::from_utf8_lossy(&body).into_owned())}else{None}}),
                None,
            ))
        };
        tokio::time::timeout(Duration::from_secs(10), work)
            .await
            .map_err(|_| "DEADLINE_EXCEEDED")?
    }
    pub(crate) async fn security_port(
        &self,
        host: &str,
        port: u16,
        policy: &Value,
    ) -> Result<bool, &'static str> {
        let url = endpoint_url(host, "https", port)?;
        let work = async {
            let _low = self.low.acquire().await.map_err(|_| "CANCELLED")?;
            let plan = self.plan(&url, policy).await?;
            let _permit = self.permits.acquire().await.map_err(|_| "CANCELLED")?;
            Ok(
                tokio::time::timeout(Duration::from_secs(2), self.dial(plan.address))
                    .await
                    .is_ok_and(|r| r.is_ok()),
            )
        };
        tokio::time::timeout(Duration::from_secs(8), work)
            .await
            .map_err(|_| "DEADLINE_EXCEEDED")?
    }
    pub(crate) async fn security_tls(&self, host: &str, policy: &Value) -> Value {
        let work = async {
            let _low = self.low.acquire().await.map_err(|_| "CANCELLED")?;
            let url = endpoint_url(host, "https", 443)?;
            self.probe_tls(&url, policy).await
        };
        match tokio::time::timeout(Duration::from_secs(10), work).await {
            Ok(Ok(v)) => v,
            Ok(Err(code)) => serde_json::json!({"error":code,"valid":null,"verified":false}),
            Err(_) => {
                serde_json::json!({"error":"DEADLINE_EXCEEDED","valid":null,"verified":false})
            }
        }
    }
    pub fn active_probes(&self) -> usize {
        16usize.saturating_sub(self.permits.available_permits())
    }
    async fn plan(&self, url: &Url, policy: &Value) -> Result<ConnectionPlan, &'static str> {
        self.plan_with_timing(url, policy, None).await
    }

    async fn plan_with_timing(
        &self,
        url: &Url,
        policy: &Value,
        dns_ms: Option<&mut Option<f64>>,
    ) -> Result<ConnectionPlan, &'static str> {
        #[cfg(test)]
        if let Some((answers, _)) = &self.fixture {
            let (host, port) = target_identity(url)?;
            let lookup = self.fixture_lookups.fetch_add(1, Ordering::SeqCst);
            let answers = if self.fixture_rebind && lookup > 0 {
                vec!["127.0.0.1".parse().unwrap()]
            } else {
                answers.clone()
            };
            let actual = host.parse::<IpAddr>().map(|ip| vec![ip]).unwrap_or(answers);
            return authorize_plan(host, port, url.scheme(), &actual, policy);
        }
        resolve(url, policy, dns_ms).await
    }
    async fn dial(&self, address: SocketAddr) -> Result<TcpStream, &'static str> {
        #[cfg(test)]
        if self
            .fixture_connect_failures
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err("CONNECT_FAILED");
        }
        #[cfg(test)]
        if let Some((_, mapped)) = self.fixture {
            return connect(if address.port() == 80 {
                self.fixture_http.unwrap_or(mapped)
            } else {
                mapped
            })
            .await;
        }
        connect(address).await
    }
    async fn probe_tls(&self, url: &Url, policy: &Value) -> Result<Value, &'static str> {
        let first = self.probe_tls_once(url, policy).await;
        if first.as_ref().err().is_some_and(|code| retryable(code)) {
            retry_wait().await;
            self.probe_tls_once(url, policy).await
        } else {
            first
        }
    }
    async fn probe_tls_once(&self, url: &Url, policy: &Value) -> Result<Value, &'static str> {
        let plan = self.plan(url, policy).await?;
        let _permit = self.permits.acquire().await.map_err(|_| "CANCELLED")?;
        let tcp = self.dial(plan.address).await?;
        let name = ServerName::try_from(plan.host.clone()).map_err(|_| "INVALID_TARGET")?;
        match tokio::time::timeout(
            STEP,
            TlsConnector::from(self.tls.clone()).connect(name, tcp),
        )
        .await
        {
            Err(_) => Err("TLS_TIMEOUT"),
            Ok(Err(_)) => self.diagnostic(&plan, policy).await,
            Ok(Ok(tls)) => Ok(certificate(tls.get_ref().1, &policy["settings"])),
        }
    }
    async fn diagnostic(
        &self,
        plan: &ConnectionPlan,
        policy: &Value,
    ) -> Result<Value, &'static str> {
        // Caller already owns the same permit through verification and this sequential probe.
        let tcp = self.dial(plan.address).await?;
        let name = ServerName::try_from(plan.host.clone()).map_err(|_| "INVALID_TARGET")?;
        let mut config = (*self.tls).clone();
        config
            .dangerous()
            .set_certificate_verifier(Arc::new(DiagnosticVerifier));
        let tls = tokio::time::timeout(
            STEP,
            TlsConnector::from(Arc::new(config)).connect(name, tcp),
        )
        .await
        .map_err(|_| "TLS_TIMEOUT")?
        .map_err(|_| "TLS_DIAGNOSTIC_FAILED")?;
        let mut metadata = certificate(tls.get_ref().1, &policy["settings"]);
        metadata["verified"] = json!(false);
        metadata["valid"] = json!(false);
        metadata["certificate_valid_now"] = json!(false);
        metadata["note"] = json!("Unverified certificate diagnostic only; no content fetched");
        metadata["error"] = json!("TLS_VERIFICATION_FAILED");
        Ok(metadata)
    }
    async fn fetch(
        &self,
        url: Url,
        policy: &Value,
        result: &mut Value,
        timings: &mut HttpTimings,
    ) -> Result<(), &'static str> {
        let first = self.fetch_once(url.clone(), policy, result, timings).await;
        if first.as_ref().err().is_some_and(|code| retryable(code)) {
            retry_wait().await;
            // A second attempt starts at the original URL and validates every DNS answer again.
            *result = empty_result(result["domain"].as_str().unwrap_or_default());
            result["evidence"]["http_attempts"] = json!(2);
            self.fetch_once(url, policy, result, timings).await
        } else {
            result["evidence"]["http_attempts"] = json!(1);
            first
        }
    }
    async fn fetch_once(
        &self,
        mut url: Url,
        policy: &Value,
        result: &mut Value,
        timings: &mut HttpTimings,
    ) -> Result<(), &'static str> {
        let started = Instant::now();
        let (origin_host, _) = target_identity(&url)?;
        let expected_final_url = policy["expected_http_final_url"].as_str();
        if expected_final_url.is_some() {
            result["http"]["final_url_validation"] = json!("incomplete");
        }
        let mut visited = BTreeSet::new();
        let mut chain = Vec::new();
        result["http"]["redirect_count"] = json!(0);
        result["http"]["redirect_chain"] = json!([]);
        for hop in 0..=MAX_REDIRECTS {
            if !visited.insert(url.to_string()) {
                return Err("REDIRECT_LOOP");
            }
            let plan = self
                .plan_with_timing(&url, policy, Some(&mut timings.dns_ms))
                .await?;
            if hop == 0 && origin_host.parse::<IpAddr>().is_err() {
                result["_dns_addresses"] = json!(plan.addresses);
            }
            result["evidence"]["approved_ip"] = json!(plan.address.ip().to_string());
            result["http"]["resolved_ip"] = json!(plan.address.ip().to_string());
            let _permit = self.permits.acquire().await.map_err(|_| "CANCELLED")?;
            let tcp = {
                let _timer = StageTimer::new(Some(&mut timings.tcp_ms));
                self.dial(plan.address).await?
            };
            let (response, guard) = if url.scheme() == "https" {
                let name = ServerName::try_from(plan.host.clone()).map_err(|_| "INVALID_TARGET")?;
                let handshake = {
                    let _timer = StageTimer::new(Some(&mut timings.tls_ms));
                    tokio::time::timeout(
                        STEP,
                        TlsConnector::from(self.tls.clone()).connect(name, tcp),
                    )
                    .await
                };
                let tls = match handshake {
                    Err(_) => {
                        result["evidence"]["https_handshake_failed"] = json!(true);
                        return Err("TLS_TIMEOUT");
                    }
                    Ok(Err(_)) => {
                        result["evidence"]["https_handshake_failed"] = json!(true);
                        // This second socket is certificate-only: no HTTP request is ever sent.
                        if let Ok(metadata) = self.diagnostic(&plan, policy).await {
                            result["ssl"] = metadata;
                        }
                        return Err("TLS_VERIFICATION_FAILED");
                    }
                    Ok(Ok(tls)) => tls,
                };
                if hop == 0 {
                    result["ssl"] = certificate(tls.get_ref().1, &policy["settings"]);
                }
                request(tls, &url, Some(&mut timings.ttfb_ms), COMPRESSED_ENCODINGS).await?
            } else {
                request(tcp, &url, Some(&mut timings.ttfb_ms), COMPRESSED_ENCODINGS).await?
            };
            let status = response.status();
            result["http"]["reachable"] = json!(true);
            result["http"]["status_code"] = json!(status.as_u16());
            result["http"]["status_text"] = json!(status.canonical_reason().unwrap_or("Unknown"));
            result["http"]["online"] = json!(if policy["accepted_http_status_codes"].is_array() {
                false
            } else if policy["health_policy"].as_str() == Some("healthy_2xx3xx") {
                status.is_success() || status.is_redirection()
            } else {
                status.as_u16() < 500
            });
            result["http"]["latency_ms"] = json!(started.elapsed().as_secs_f64() * 1000.0);
            result["http"]["http_version"] = json!("HTTP/1.1");
            result["http"]["final_url"] = json!(sanitize(&url));
            for (header, key, max) in [
                ("server", "server", 255),
                ("content-type", "content_type", 100),
            ] {
                if let Some(v) = response.headers().get(header).and_then(|v| v.to_str().ok()) {
                    result["http"][key] = json!(
                        v.chars()
                            .filter(|v| !v.is_control())
                            .take(max)
                            .collect::<String>()
                    );
                }
            }
            // Only expose stable descriptive fields, never cookies, auth, Location or arbitrary target headers.
            result["http"]["headers"] = json!({"server":result["http"]["server"],"content-type":result["http"]["content_type"]});
            if status.is_redirection() && [301, 302, 303, 307, 308].contains(&status.as_u16()) {
                if expected_final_url.is_some() {
                    result["http"]["online"] = json!(false);
                }
                let destination = response
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or("INVALID_REDIRECT")?;
                if destination.len() > 2048
                    || destination.chars().any(char::is_control)
                    || destination.contains('\\')
                {
                    return Err("INVALID_REDIRECT");
                }
                let next = url.join(destination).map_err(|_| "INVALID_REDIRECT")?;
                let (next_host, next_port) = target_identity(&next)?;
                if url.scheme() == "https"
                    && next.scheme() == "http"
                    && !http_downgrade_allowed(&origin_host, &next_host, next_port, policy)
                {
                    return Err("HTTPS_DOWNGRADE_DENIED");
                }
                if hop == MAX_REDIRECTS {
                    return Err("REDIRECT_LIMIT");
                }
                chain.push(sanitize(&url));
                result["http"]["redirect_count"] = json!(chain.len());
                result["http"]["redirect_chain"] = json!(chain);
                drop(response);
                drop(guard);
                drop(_permit);
                url = next;
                continue;
            }
            result["_http_headers"] = crate::http_header_changes::capture(response.headers());
            if let Ok(origin) = endpoint_url(&plan.host, url.scheme(), plan.address.port()) {
                result["_redirect_destination"] =
                    json!(crate::redirect_destination::Destination::new(
                        sanitize(&origin),
                        url.path(),
                        hop > 0,
                    ));
            }
            if let Some(codes) = policy["accepted_http_status_codes"].as_array() {
                let accepted = codes.contains(&json!(status.as_u16()));
                result["http"]["online"] = json!(accepted);
                result["http"]["status_mismatch"] = json!(!accepted);
                result["http"]["accepted_status_codes"] = json!(codes);
            }
            if let Some(expected) = expected_final_url {
                let matched = parse_expected_http_final_url(expected).is_ok_and(|expected| {
                    expected.scheme() == url.scheme()
                        && target_identity(&expected).is_ok_and(|(host, port)| {
                            host == plan.host && port == plan.address.port()
                        })
                        && expected.path() == url.path()
                });
                result["http"]["final_url_validation"] =
                    json!(if matched { "matched" } else { "mismatch" });
                if !matched {
                    result["http"]["online"] = json!(false);
                }
            }
            let min_size = policy["min_response_size_bytes"].as_u64();
            let max_size = policy["max_response_size_bytes"].as_u64();
            let size_policy = min_size.is_some() || max_size.is_some();
            result["http"]["response_size_actual_bytes"] = Value::Null;
            result["http"]["response_size_read_bytes"] = json!(0);
            if size_policy {
                result["http"]["min_response_size_bytes"] = json!(min_size);
                result["http"]["max_response_size_bytes"] = json!(max_size);
                result["http"]["response_size_validation"] = json!("incomplete");
            }
            let required = policy["required_http_keyword"].as_str();
            let forbidden = policy["forbidden_http_keyword"].as_str();
            let expected_title = policy["expected_http_title"].as_str();
            let title_rules = crate::html_title::tracking_rules(&policy["http_title_tracking"]);
            let element_rules =
                crate::html_elements::rules(&policy["stable_html_selectors"]).unwrap_or_default();
            let track_elements = !element_rules.is_empty();
            let mut html_body =
                (expected_title.is_some() || title_rules.is_some() || track_elements).then(|| {
                    let content_type = response
                        .headers()
                        .get("content-type")
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_owned);
                    (content_type, Vec::new())
                });
            let overlap_bytes = required
                .map_or(0, str::len)
                .max(forbidden.map_or(0, str::len))
                .saturating_sub(1);
            let mut keyword_overlap = Vec::new();
            let mut required_found = false;
            let mut forbidden_found = false;
            let status_online = result["http"]["online"].as_bool() == Some(true);
            // Absence can only be confirmed once the body has been read in full.
            if required.is_some() {
                result["http"]["keyword_validation"] = json!("incomplete");
            }
            if forbidden.is_some() {
                result["http"]["forbidden_keyword_validation"] = json!("incomplete");
            }
            if expected_title.is_some() {
                result["http"]["title_validation"] = json!("incomplete");
            }
            if title_rules.is_some() {
                result["http"]["title_comparison"] = json!({"status":"incomplete"});
            }
            if track_elements {
                result["http"]["content_elements"] = json!(
                    element_rules
                        .iter()
                        .map(|rule| json!({"selector":rule.selector,"status":"incomplete"}))
                        .collect::<Vec<_>>()
                );
            }
            if required.is_some() || forbidden.is_some() || expected_title.is_some() {
                result["http"]["online"] = json!(false);
            }
            let encoding = response
                .headers()
                .get("content-encoding")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("identity")
                .to_ascii_lowercase();
            let has_body = !response.body().is_end_stream();
            let identity = matches!(encoding.as_str(), "identity" | "");
            let count = Arc::new(AtomicUsize::new(0));
            let counter = count.clone();
            let body = response
                .into_body()
                .into_data_stream()
                .map_err(io::Error::other)
                .and_then(move |chunk| {
                    let over = counter
                        .fetch_add(chunk.len(), Ordering::Relaxed)
                        .saturating_add(chunk.len())
                        > BODY_CAP;
                    async move {
                        if over && !identity {
                            Err(io::Error::other("encoded body cap"))
                        } else {
                            Ok(chunk)
                        }
                    }
                });
            let reader = BufReader::new(StreamReader::new(Box::pin(body)));
            let mut reader: std::pin::Pin<Box<dyn AsyncRead + Send>> = match encoding.as_str() {
                "identity" | "" => Box::pin(reader),
                "gzip" => {
                    let mut decoder = async_compression::tokio::bufread::GzipDecoder::new(reader);
                    decoder.multiple_members(true);
                    Box::pin(decoder)
                }
                "deflate" => Box::pin(async_compression::tokio::bufread::ZlibDecoder::new(reader)),
                "br" => Box::pin(async_compression::tokio::bufread::BrotliDecoder::new(
                    reader,
                )),
                "zstd" => {
                    let mut decoder =
                        async_compression::tokio::bufread::ZstdDecoder::new_for_http(reader);
                    decoder.multiple_members(true);
                    Box::pin(decoder)
                }
                _ => {
                    result["evidence"]["body_truncated"] = json!(true);
                    return Err("UNSUPPORTED_ENCODING");
                }
            };
            let download = StageTimer::new(has_body.then_some(&mut timings.download_ms));
            let mut size = 0usize;
            let mut buffer = [0u8; 8192];
            loop {
                let read_limit = buffer.len().min(BODY_CAP + 1 - size);
                let next = tokio::time::timeout(STEP, reader.read(&mut buffer[..read_limit])).await;
                let length = match next {
                    Err(_) => {
                        result["evidence"]["body_truncated"] = json!(true);
                        return Err("BODY_TIMEOUT");
                    }
                    Ok(Err(_)) => {
                        result["evidence"]["body_truncated"] = json!(true);
                        return Err("BODY_LIMIT_OR_ENCODING");
                    }
                    Ok(Ok(n)) => n,
                };
                if length == 0 {
                    break;
                }
                let searchable = length.min(BODY_CAP - size);
                size += length;
                result["http"]["response_size_read_bytes"] = json!(size);
                result["http"]["response_size_bytes"] = json!(size.min(BODY_CAP));
                if max_size.is_some_and(|max| (size as u64) > max) {
                    result["http"]["response_size_validation"] = json!("above_maximum");
                    result["http"]["online"] = json!(false);
                }
                result["evidence"]["encoded_bytes"] =
                    json!(count.load(Ordering::Relaxed).min(BODY_CAP));
                if let Some((_, body)) = &mut html_body {
                    body.extend_from_slice(&buffer[..searchable]);
                }
                let required_pending = required.filter(|_| !required_found);
                let forbidden_pending = forbidden.filter(|_| !forbidden_found);
                if required_pending.is_some() || forbidden_pending.is_some() {
                    keyword_overlap.extend_from_slice(&buffer[..searchable]);
                    for chunk in keyword_overlap.utf8_chunks() {
                        let text = chunk.valid();
                        required_found |=
                            required_pending.is_some_and(|keyword| text.contains(keyword));
                        forbidden_found |=
                            forbidden_pending.is_some_and(|keyword| text.contains(keyword));
                    }
                    if forbidden_pending.is_some() && forbidden_found {
                        result["http"]["forbidden_keyword_validation"] = json!("detected");
                    }
                    // Retain only bytes that could start a match in the next read.
                    let start = keyword_overlap.len().saturating_sub(overlap_bytes);
                    keyword_overlap.copy_within(start.., 0);
                    keyword_overlap.truncate(keyword_overlap.len() - start);
                }
                if size > BODY_CAP {
                    result["evidence"]["body_truncated"] = json!(true);
                    // Keep the encoded-cap error for identity bodies while recording the extra byte.
                    return Err(if identity {
                        "BODY_LIMIT_OR_ENCODING"
                    } else {
                        "BODY_TOO_LARGE"
                    });
                }
            }
            drop(download);
            result["http"]["response_size_actual_bytes"] = json!(size);
            let size_validation = if max_size.is_some_and(|max| (size as u64) > max) {
                "above_maximum"
            } else if min_size.is_some_and(|min| (size as u64) < min) {
                "below_minimum"
            } else {
                "matched"
            };
            if size_policy {
                result["http"]["response_size_validation"] = json!(size_validation);
            }
            if required.is_some() {
                result["http"]["keyword_validation"] =
                    json!(if required_found { "matched" } else { "missing" });
            }
            if forbidden.is_some() && !forbidden_found {
                result["http"]["forbidden_keyword_validation"] = json!("clear");
            }
            let mut title_matches = true;
            if let Some((content_type, body)) = html_body {
                let document = crate::html_title::parse_document(&body, content_type.as_deref());
                if track_elements {
                    let mut observations = Vec::with_capacity(element_rules.len());
                    let mut fingerprints = Vec::with_capacity(element_rules.len());
                    for rule in element_rules {
                        let sample = document
                            .as_ref()
                            .map_err(|reason| *reason)
                            .and_then(|document| rule.fingerprint(document));
                        let status = match &sample {
                            Ok(_) => "observed",
                            Err(reason) => reason,
                        };
                        observations.push(json!({"selector":rule.selector,"status":status}));
                        fingerprints.push(sample.ok());
                    }
                    result["http"]["content_elements"] = json!(observations);
                    result["_html_element_fingerprints"] = json!(fingerprints);
                }
                if expected_title.is_some() || title_rules.is_some() {
                    let actual = document
                        .as_ref()
                        .map_err(|reason| *reason)
                        .and_then(crate::html_title::extract_title);
                    if let Some(expected) = expected_title {
                        let validation = match &actual {
                            Ok(actual) => crate::html_title::matches_expected(actual, expected),
                            Err(reason) => reason,
                        };
                        result["http"]["title_validation"] = json!(validation);
                        title_matches = validation == "matched";
                    }
                    if let Some(rules) = title_rules {
                        let stable =
                            actual.and_then(|title| crate::html_title::fingerprint(&title, &rules));
                        result["http"]["title_comparison"] = match stable {
                            Ok(fingerprint) => {
                                result["_title_fingerprint"] = json!(fingerprint);
                                json!({"status":"observed"})
                            }
                            Err(reason) => json!({"status":reason}),
                        };
                    }
                }
            }
            result["http"]["online"] = json!(
                status_online
                    && (required.is_none() || required_found)
                    && !forbidden_found
                    && title_matches
                    && size_validation == "matched"
            );
            drop(guard);
            return Ok(());
        }
        Err("REDIRECT_LIMIT")
    }
}
// Count plaintext header bytes before Hyper sees them; its buffer cap alone permits overshoot.
struct HeaderBound<T> {
    inner: T,
    count: usize,
    delimiter: u8,
    complete: bool,
    prefix: Vec<u8>,
    wire_count: usize,
    first_read: Option<Arc<OnceLock<Instant>>>,
}
impl<T> HeaderBound<T> {
    fn new(inner: T) -> Self {
        Self {
            inner,
            count: 0,
            delimiter: 0,
            complete: false,
            prefix: Vec::with_capacity(12),
            wire_count: 0,
            first_read: None,
        }
    }
}
impl<T: AsyncRead + Unpin> AsyncRead for HeaderBound<T> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buffer: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        let before = buffer.filled().len();
        match std::pin::Pin::new(&mut self.inner).poll_read(cx, buffer) {
            std::task::Poll::Ready(Ok(())) => {
                if self.wire_count == 0
                    && buffer.filled().len() > before
                    && let Some(first_read) = &self.first_read
                {
                    first_read.get_or_init(Instant::now);
                }
                self.wire_count = self
                    .wire_count
                    .saturating_add(buffer.filled().len() - before);
                if self.wire_count > BODY_CAP + 32768 {
                    return std::task::Poll::Ready(Err(io::Error::other("wire budget exceeded")));
                }
                if !self.complete {
                    for byte in &buffer.filled()[before..] {
                        self.count += 1;
                        if self.prefix.len() < 12 {
                            self.prefix.push(*byte);
                        }
                        if self.count > 32768 {
                            return std::task::Poll::Ready(Err(io::Error::other(
                                "header budget exceeded",
                            )));
                        }
                        self.delimiter = match (self.delimiter, *byte) {
                            (0, b'\r') => 1,
                            (1, b'\n') => 2,
                            (2, b'\r') => 3,
                            (3, b'\n') => 4,
                            (_, b'\r') => 1,
                            _ => 0,
                        };
                        if self.delimiter == 4 {
                            if self.prefix.get(9) == Some(&b'1') {
                                self.prefix.clear();
                                self.delimiter = 0;
                            } else {
                                self.complete = true;
                                break;
                            }
                        }
                    }
                }
                std::task::Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}
impl<T: AsyncWrite + Unpin> AsyncWrite for HeaderBound<T> {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        data: &[u8],
    ) -> std::task::Poll<io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, data)
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
struct ConnectionGuard(tokio::task::JoinHandle<()>);
impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}
async fn validate_endpoint_json(
    response: hyper::Response<hyper::body::Incoming>,
    rule: &crate::monitoring_endpoints::JsonRule,
) -> Result<(), &'static str> {
    let is_json = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(|value| value.trim().to_ascii_lowercase())
        .and_then(|value| {
            value.strip_prefix("application/").map(|subtype| {
                subtype == "json"
                    || subtype
                        .strip_suffix("+json")
                        .is_some_and(|prefix| !prefix.is_empty())
            })
        })
        .unwrap_or(false);
    if !is_json {
        return Err("JSON_CONTENT_TYPE");
    }
    if response
        .headers()
        .get_all("content-encoding")
        .iter()
        .any(|value| !value.as_bytes().eq_ignore_ascii_case(b"identity"))
    {
        return Err("JSON_UNSUPPORTED_ENCODING");
    }
    let stream = response
        .into_body()
        .into_data_stream()
        .map_err(io::Error::other);
    let mut reader = StreamReader::new(Box::pin(stream)).take(JSON_ENDPOINT_CAP + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| "JSON_BODY_INCOMPLETE")?;
    if bytes.len() as u64 > JSON_ENDPOINT_CAP {
        return Err("JSON_BODY_LIMIT");
    }
    rule.check(&bytes)
}

async fn request<T>(
    io: T,
    url: &Url,
    ttfb_ms: Option<&mut Option<f64>>,
    accept_encoding: &str,
) -> Result<(hyper::Response<hyper::body::Incoming>, ConnectionGuard), &'static str>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut bounded = HeaderBound::new(io);
    let first_read = ttfb_ms.as_ref().map(|_| Arc::new(OnceLock::new()));
    bounded.first_read = first_read.clone();
    let (mut sender, connection) = http1::Builder::new()
        .max_buf_size(32768)
        .max_headers(100)
        .handshake::<_, Empty<Bytes>>(TokioIo::new(bounded))
        .await
        .map_err(|_| "HTTP_PROTOCOL_ERROR")?;
    let guard = ConnectionGuard(tokio::spawn(async move {
        let _ = connection.await;
    }));
    let host = &url[url::Position::BeforeHost..url::Position::AfterPort];
    let target = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let req = Request::builder()
        .method("GET")
        .uri(target)
        .header("host", host)
        .header("connection", "close")
        .header("accept-encoding", accept_encoding)
        .header("user-agent", "App-Mon-Rust/0.1")
        .body(Empty::<Bytes>::new())
        .map_err(|_| "INVALID_TARGET")?;
    let _timer = ttfb_ms
        .zip(first_read)
        .map(|(target, first_read)| FirstByteTimer {
            started: Instant::now(),
            first_read,
            target,
        });
    let response = tokio::time::timeout(STEP, sender.send_request(req))
        .await
        .map_err(|_| "HEADER_TIMEOUT")?
        .map_err(|_| "HEADER_LIMIT_OR_PROTOCOL")?;
    Ok((response, guard))
}
fn retryable(code: &str) -> bool {
    matches!(
        code,
        "CONNECT_FAILED"
            | "CONNECT_TIMEOUT"
            | "DNS_FAILED"
            | "DNS_TIMEOUT"
            | "TLS_TIMEOUT"
            | "HEADER_TIMEOUT"
    )
}
async fn retry_wait() {
    let jitter = rand::random::<u64>() % 101;
    tokio::time::sleep(Duration::from_millis(100 + jitter)).await;
}

async fn connect(address: SocketAddr) -> Result<TcpStream, &'static str> {
    tokio::time::timeout(STEP, TcpStream::connect(address))
        .await
        .map_err(|_| "CONNECT_TIMEOUT")?
        .map_err(|_| "CONNECT_FAILED")
}
#[derive(Debug)]
pub struct ConnectionPlan {
    pub host: String,
    pub address: SocketAddr,
    addresses: Vec<IpAddr>,
}
pub fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v) => v.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        _ => ip,
    }
}
fn permanent(ip: IpAddr) -> bool {
    match normalize_ip(ip) {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_unspecified()
                || v.is_loopback()
                || v.is_multicast()
                || v.is_link_local()
                || o[0] == 0
                || o[0] >= 240
                || v == std::net::Ipv4Addr::new(100, 100, 100, 200)
                || v == std::net::Ipv4Addr::new(168, 63, 129, 16)
        }
        IpAddr::V6(v) => {
            let segments = v.segments();
            v.is_unspecified()
                || v.is_loopback()
                || v.is_multicast()
                || (segments[0] & 0xffc0) == 0xfe80
                // Transition prefixes can route IPv4 even though the socket is IPv6.
                || segments[..6] == [0; 6]
                || segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
                || segments[..3] == [0x64, 0xff9b, 1]
                || segments[0] == 0x2002
                || segments[..2] == [0x2001, 0]
                || v == "fd00:ec2::254"
                    .parse::<std::net::Ipv6Addr>()
                    .expect("metadata address")
        }
    }
}
fn global(ip: IpAddr) -> bool {
    let ranges: &[&str] = match normalize_ip(ip) {
        IpAddr::V4(_) => &[
            "0.0.0.0/8",
            "10.0.0.0/8",
            "100.64.0.0/10",
            "127.0.0.0/8",
            "169.254.0.0/16",
            "172.16.0.0/12",
            "192.0.0.0/24",
            "192.0.2.0/24",
            "192.88.99.0/24",
            "192.168.0.0/16",
            "198.18.0.0/15",
            "198.51.100.0/24",
            "203.0.113.0/24",
            "224.0.0.0/4",
            "240.0.0.0/4",
        ],
        IpAddr::V6(_) => &[
            "::/96",
            "64:ff9b::/96",
            "64:ff9b:1::/48",
            "100::/64",
            "2001::/23",
            "2001:db8::/32",
            "2002::/16",
            "3fff::/20",
            "5f00::/16",
            "fc00::/7",
            "fe80::/10",
            "fec0::/10",
            "ff00::/8",
        ],
    };
    !permanent(ip)
        && ranges.iter().all(|range| {
            !range
                .parse::<IpNet>()
                .expect("constant CIDR")
                .contains(&normalize_ip(ip))
        })
        && match normalize_ip(ip) {
            IpAddr::V6(v) => (v.segments()[0] & 0xe000) == 0x2000,
            IpAddr::V4(_) => true,
        }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DomainSuffixRule {
    pub root: String,
}

impl DomainSuffixRule {
    pub(crate) fn valid(&self) -> bool {
        self.root.contains('.')
            && self.root.parse::<IpAddr>().is_err()
            && crate::domains::canonicalize(&self.root).is_ok_and(|root| root == self.root)
    }
}

fn domain_suffix_allowed(host: &str, policy: &Value) -> bool {
    let Ok(host) = crate::domains::canonicalize(host) else {
        return false;
    };
    if host.parse::<IpAddr>().is_ok() {
        return false;
    }
    policy["domain_suffix_allowlist"]
        .as_array()
        .is_some_and(|rules| {
            rules.iter().any(|value| {
                serde_json::from_value::<DomainSuffixRule>(value.clone()).is_ok_and(|rule| {
                    rule.valid()
                        && (host == rule.root
                            || host
                                .strip_suffix(&rule.root)
                                .is_some_and(|prefix| prefix.ends_with('.')))
                })
            })
        })
}

fn entry_matches_endpoint(entry: &Value, host: &str, port: u16, scheme: &str) -> bool {
    entry["host"].as_str() == Some(host)
        && entry["ports"].as_array().is_some_and(|ports| {
            ports
                .iter()
                .any(|value| value.as_u64() == Some(u64::from(port)))
        })
        && entry["schemes"]
            .as_array()
            .is_some_and(|schemes| schemes.iter().any(|value| value.as_str() == Some(scheme)))
}

fn http_downgrade_allowed(origin_host: &str, next_host: &str, port: u16, policy: &Value) -> bool {
    let explicit_destination =
        policy["private_target_allowlist"]
            .as_array()
            .is_some_and(|entries| {
                entries
                    .iter()
                    .any(|entry| entry_matches_endpoint(entry, next_host, port, "http"))
            });
    (policy["allow_http_fallback"].as_bool() == Some(true)
        && (origin_host == next_host || explicit_destination))
        || domain_suffix_allowed(next_host, policy)
}

pub fn validate_addresses(
    host: &str,
    port: u16,
    scheme: &str,
    answers: &[IpAddr],
    policy: &Value,
) -> Result<Vec<IpAddr>, &'static str> {
    if answers.is_empty() || answers.len() > 64 {
        return Err("DNS_FAILED");
    }
    let host = crate::domains::canonicalize(host).map_err(|_| "INVALID_TARGET")?;
    let entries = policy["private_target_allowlist"].as_array();
    let host_bound = entries.is_some_and(|entries| {
        entries
            .iter()
            .any(|entry| entry["host"].as_str() == Some(host.as_str()))
    });
    let standard_port = matches!((scheme, port), ("https", 443) | ("http", 80));
    let suffix_allowed = !host_bound && standard_port && domain_suffix_allowed(&host, policy);
    let mut normalized = BTreeSet::new();
    for raw in answers {
        let ip = normalize_ip(*raw);
        if permanent(ip) {
            return Err("TARGET_NOT_ALLOWED");
        }
        let allowed = entries.is_some_and(|entries| {
            entries.iter().any(|entry| {
                entry_matches_endpoint(entry, &host, port, scheme)
                    && entry["cidrs"].as_array().is_some_and(|cidrs| {
                        cidrs.iter().any(|v| {
                            v.as_str()
                                .and_then(|s| s.parse::<IpNet>().ok())
                                .is_some_and(|cidr| cidr.contains(&ip))
                        })
                    })
            })
        });
        let suffix_address_allowed = suffix_allowed
            && (global(ip)
                || match ip {
                    IpAddr::V4(ip) => ip.is_private(),
                    IpAddr::V6(ip) => (ip.segments()[0] & 0xfe00) == 0xfc00,
                });
        if !allowed && !suffix_address_allowed && (host_bound || !(global(ip) && standard_port)) {
            return Err("TARGET_NOT_ALLOWED");
        }
        normalized.insert(ip);
    }
    Ok(normalized.into_iter().collect())
}
fn endpoint_url(host: &str, scheme: &str, port: u16) -> Result<Url, &'static str> {
    let host = crate::domains::canonicalize(host).map_err(|_| "INVALID_TARGET")?;
    let authority = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    Url::parse(&format!("{scheme}://{authority}:{port}/")).map_err(|_| "INVALID_TARGET")
}

pub(crate) fn parse_expected_http_final_url(raw: &str) -> Result<Url, &'static str> {
    if raw.len() > 2048
        || raw
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return Err("INVALID_TARGET");
    }
    let url = Url::parse(raw).map_err(|_| "INVALID_TARGET")?;
    target_identity(&url)?;
    if url.query().is_some() {
        return Err("INVALID_TARGET");
    }
    Ok(url)
}

fn target_identity(url: &Url) -> Result<(String, u16), &'static str> {
    if !["http", "https"].contains(&url.scheme())
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.as_str().len() > 2048
    {
        return Err("INVALID_TARGET");
    }
    let raw = url.host_str().ok_or("INVALID_TARGET")?;
    let host =
        crate::domains::canonicalize(raw.trim_matches(['[', ']'])).map_err(|_| "INVALID_TARGET")?;
    let port = url
        .port_or_known_default()
        .filter(|port| *port != 0)
        .ok_or("INVALID_TARGET")?;
    Ok((host, port))
}

fn authorize_plan(
    host: String,
    port: u16,
    scheme: &str,
    answers: &[IpAddr],
    policy: &Value,
) -> Result<ConnectionPlan, &'static str> {
    let approved = validate_addresses(&host, port, scheme, answers, policy)?;
    Ok(ConnectionPlan {
        host,
        address: SocketAddr::new(approved[0], port),
        addresses: approved,
    })
}

fn dns_query_name(host: &str) -> std::borrow::Cow<'_, str> {
    if host.contains('.') {
        // FQDN policy matches must not be resolved under a different search suffix.
        format!("{host}.").into()
    } else {
        // Keep local single-label service discovery. Its answers face the same address policy.
        host.into()
    }
}

async fn resolve(
    url: &Url,
    policy: &Value,
    dns_ms: Option<&mut Option<f64>>,
) -> Result<ConnectionPlan, &'static str> {
    let (host, port) = target_identity(url)?;
    let answers = if let Ok(ip) = host.parse() {
        vec![ip]
    } else {
        let query = dns_query_name(&host);
        let _timer = StageTimer::new(dns_ms);
        tokio::time::timeout(STEP, tokio::net::lookup_host((query.as_ref(), port)))
            .await
            .map_err(|_| "DNS_TIMEOUT")?
            .map_err(|_| "DNS_FAILED")?
            .take(65)
            .map(|a| a.ip())
            .collect()
    };
    authorize_plan(host, port, url.scheme(), &answers, policy)
}
fn sanitize(url: &Url) -> String {
    crate::redaction::origin(url.as_str())
}
fn stage(code: &str) -> &'static str {
    if code.starts_with("DNS") {
        "dns"
    } else if code.starts_with("CONNECT") {
        "connect"
    } else if code.starts_with("TLS") {
        "tls"
    } else if code.starts_with("BODY") || code == "UNSUPPORTED_ENCODING" {
        "body"
    } else if matches!(
        code,
        "TARGET_NOT_ALLOWED" | "INVALID_TARGET" | "HTTPS_DOWNGRADE_DENIED"
    ) {
        "policy"
    } else if code == "DEADLINE_EXCEEDED" || code == "CANCELLED" {
        "deadline"
    } else {
        "http"
    }
}
fn empty_result(host: &str) -> Value {
    json!({"domain":host,"checked_at":chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true),"http":{"reachable":false,"online":false,"status_code":null,"status_text":null,"latency_ms":null,"resolved_ip":null,"http_version":null,"server":null,"content_type":null,"response_size_bytes":0,"redirect_count":0,"redirect_chain":[],"final_url":null,"headers":{},"note":null,"error":null},"ssl":{"valid":false,"subject":null,"issuer":null,"issuer_detail":{},"subject_detail":{},"expiry_date":null,"issued_date":null,"days_remaining":null,"tls_version":null,"cipher_suite":null,"cipher_bits":null,"san_domains":[],"wildcard":false,"grade":null,"serial_number":null,"self_signed":false,"verified":false,"note":null,"error":null},"error":null,"monitoring_paused":false,"evidence":{"failure_stage":null,"error_code":null,"approved_ip":null,"total_duration_ms":null,"body_truncated":false,"encoded_bytes":0}})
}
fn certificate(connection: &rustls::ClientConnection, settings: &Value) -> Value {
    let mut out = empty_result("")["ssl"].clone();
    out["verified"] = json!(true);
    out["tls_version"] = json!(connection.protocol_version().map(|v| match v {
        rustls::ProtocolVersion::TLSv1_3 => "TLSv1.3",
        rustls::ProtocolVersion::TLSv1_2 => "TLSv1.2",
        _ => "Unknown",
    }));
    if let Some(cipher) = connection.negotiated_cipher_suite() {
        let name = format!("{:?}", cipher.suite());
        out["cipher_bits"] = json!(if name.contains("AES_128") { 128 } else { 256 });
        out["cipher_suite"] = json!(name);
    }
    if let Some(der) = connection.peer_certificates().and_then(|v| v.first())
        && let Ok((_, cert)) = x509_parser::parse_x509_certificate(der.as_ref())
    {
        out["fingerprint_sha256"] = json!(format!("{:x}", Sha256::digest(der.as_ref())));
        out["issuer_fingerprint_sha256"] =
            json!(format!("{:x}", Sha256::digest(cert.issuer().as_raw())));
        out["not_before"] = json!(
            chrono::DateTime::from_timestamp(cert.validity().not_before.timestamp(), 0)
                .map(|v| v.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        );
        let now = chrono::Utc::now().timestamp();
        let expires = cert.validity().not_after.timestamp();
        let days = (expires - now).div_euclid(86400);
        let name = |value: &x509_parser::x509::X509Name<'_>| {
            let mut map = serde_json::Map::new();
            for attr in value.iter_attributes() {
                if let Ok(v) = attr.as_str() {
                    let oid = attr.attr_type().to_id_string();
                    let key = match oid.as_str() {
                        "2.5.4.3" => "commonName",
                        "2.5.4.10" => "organizationName",
                        "2.5.4.6" => "countryName",
                        "2.5.4.4" => "surname",
                        "2.5.4.5" => "serialNumber",
                        "2.5.4.7" => "localityName",
                        "2.5.4.8" => "stateOrProvinceName",
                        "2.5.4.9" => "streetAddress",
                        "2.5.4.11" => "organizationalUnitName",
                        "2.5.4.12" => "title",
                        "2.5.4.42" => "givenName",
                        "0.9.2342.19200300.100.1.25" => "domainComponent",
                        "1.2.840.113549.1.9.1" => "emailAddress",
                        _ => oid.as_str(),
                    };
                    map.insert(
                        key.into(),
                        json!(
                            v.chars()
                                .filter(|c| !c.is_control())
                                .take(255)
                                .collect::<String>()
                        ),
                    );
                }
            }
            Value::Object(map)
        };
        let subject = name(cert.subject());
        let issuer = name(cert.issuer());
        out["subject"] = subject.get("commonName").cloned().unwrap_or(Value::Null);
        out["issuer"] = issuer
            .get("organizationName")
            .or_else(|| issuer.get("commonName"))
            .cloned()
            .unwrap_or(Value::Null);
        out["subject_detail"] = subject;
        out["issuer_detail"] = issuer;
        out["expiry_date"] = json!(
            chrono::DateTime::from_timestamp(expires, 0).map(|v| v.format("%Y-%m-%d").to_string())
        );
        out["issued_date"] = json!(
            chrono::DateTime::from_timestamp(cert.validity().not_before.timestamp(), 0)
                .map(|v| v.format("%Y-%m-%d").to_string())
        );
        out["days_remaining"] = json!(days);
        out["valid"] = json!(days > 0);
        out["certificate_valid_now"] =
            json!(expires > now && cert.validity().not_before.timestamp() <= now);
        out["not_after"] = json!(
            chrono::DateTime::from_timestamp(expires, 0)
                .map(|v| v.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        );
        let sans = cert
            .subject_alternative_name()
            .ok()
            .flatten()
            .map(|ext| {
                ext.value
                    .general_names
                    .iter()
                    .filter_map(|n| {
                        if let x509_parser::extensions::GeneralName::DNSName(s) = n {
                            Some(s.chars().take(253).collect::<String>())
                        } else {
                            None
                        }
                    })
                    .take(100)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out["wildcard"] = json!(sans.iter().any(|s| s.starts_with("*.")));
        out["san_domains"] = json!(sans);
        out["self_signed"] = json!(cert.subject() == cert.issuer());
        out["serial_number"] = json!(
            cert.raw_serial_as_string()
                .replace(':', "")
                .to_ascii_uppercase()
        );
        let score_value = |name: &str, default: i64| settings[name].as_i64().unwrap_or(default);
        let tls = out["tls_version"].as_str().unwrap_or("");
        let cipher = out["cipher_suite"].as_str().unwrap_or("");
        let score = if tls.contains("1.3") {
            score_value("grade_tls13_score", 50)
        } else {
            score_value("grade_tls12_score", 35)
        } + if cipher.contains("AES_256") || cipher.contains("CHACHA20") {
            score_value("grade_aes256_score", 30)
        } else {
            score_value("grade_aes128_score", 20)
        } + if days > 60 {
            score_value("grade_days60_score", 20)
        } else if days > 14 {
            score_value("grade_days14_score", 10)
        } else {
            0
        };
        out["grade"] = json!(if days <= 0 {
            "F"
        } else if score >= score_value("grade_a_threshold", 90) {
            "A"
        } else if score >= score_value("grade_b_threshold", 75) {
            "B"
        } else if score >= score_value("grade_c_threshold", 60) {
            "C"
        } else {
            "D"
        });
    }
    out
}

/// Validate admission using the same DNS/address policy as every subsequent dial.
pub async fn admit(host: &str, policy: &Value, tls_port: u16) -> Result<(), &'static str> {
    resolve(&endpoint_url(host, "https", 443)?, policy, None).await?;
    if tls_port != 443 {
        resolve(&endpoint_url(host, "https", tls_port)?, policy, None).await?;
    }
    Ok(())
}

#[derive(Debug)]
struct DiagnosticVerifier;
impl rustls::client::danger::ServerCertVerifier for DiagnosticVerifier {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use tokio::io::AsyncWriteExt;
    const CERT: &str = "MIIDIjCCAgqgAwIBAgIUf/Qb4qSdcD30yqzlfq4LX4TNBUQwDQYJKoZIhvcNAQELBQAwGjEYMBYGA1UEAwwPZml4dHVyZS5leGFtcGxlMB4XDTI2MTEyNjE1MjYxNloXDTM1MDIxMjE1MjYxNlowGjEYMBYGA1UEAwwPZml4dHVyZS5leGFtcGxlMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAid6yT0WoqxElU5e62x9xRZgifosDhzLrjZWQB9C8zaAG1jsICUhxo40kbvkJCVkP2GdujzhhByH1aK11COAKw0OdDABBx5i7WYJVNH0Liqe+/ALRu8n9B27vWyhnYcOjcIbI71N12f4QoZJL7rAo6/4XqYJ9t16HpMkQIXa2frK2XB7xOvyEOJ0IWyX5uOJwUCn4uQ+ygkDtRzcYlFgz9Uh3vKAaPshHcMHNAlen2GFDjug4TlG6w3flHM0w4LdJrAArkWUZGs5k0LMRqXzEjYYE1ewiOVFaHHXSJH4Yv0kBtQAYBXfFgfTPUMwG3x63eD3vtyAgbIb4MG+iity4VQIDAQABo2AwXjAdBgNVHQ4EFgQU6BZq0X6Dcs5Zy/zmd8xMHI4BuWwwGgYDVR0RBBMwEYIPZml4dHVyZS5leGFtcGxlMAwGA1UdEwEB/wQCMAAwEwYDVR0lBAwwCgYIKwYBBQUHAwEwDQYJKoZIhvcNAQELBQADggEBAIHc4nAnC7p3oU/CO7P/4UyA/aoChbbz8sCGDp6C3maC8EbhMyVBj6A2XRJFBMS2FVbGLy+XTQoM0tL2hR5nF0CNwv0cDQpXc437fH2rleQBKz4Xacbqd0nFuvu354MNfp/F2iMukYY8Nc0moVdFKYlDPtEl6dW6lxtO+CleudfAGxh3YZ6pQfIboiXwvKXwevsU2Mw7wY8FH9PjnyxtOESKkvtTdYfuvW5x2yk4KaGyKJ5H2nE08AzSaMCS/aSIRG/mk4TXePgoQIkL035gwo+XrVUSXgpNmqIjphDbFzajJUURSInTVtbSR8HLc9FsJttDGWIrw6XkJ2UCPmLwn2M=";
    const KEY: &str = "MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQCJ3rJPRairESVTl7rbH3FFmCJ+iwOHMuuNlZAH0LzNoAbWOwgJSHGjjSRu+QkJWQ/YZ26POGEHIfVorXUI4ArDQ50MAEHHmLtZglU0fQuKp778AtG7yf0Hbu9bKGdhw6NwhsjvU3XZ/hChkkvusCjr/hepgn23XoekyRAhdrZ+srZcHvE6/IQ4nQhbJfm44nBQKfi5D7KCQO1HNxiUWDP1SHe8oBo+yEdwwc0CV6fYYUOO6DhOUbrDd+UczTDgt0msACuRZRkazmTQsxGpfMSNhgTV7CI5UVocddIkfhi/SQG1ABgFd8WB9M9QzAbfHrd4Pe+3ICBshvgwb6KK3LhVAgMBAAECggEAB3DWbMLUrI7bVdydgA/9XAUu72dvRE+yOMz2ngVc+zgExnEfKOkZAPuwGLEmFLQSz9odNGuViP4DMagS5ey5h/pRMoGdCzmp+tW25YNOKSiOfSllyl3HYyxQjLnsgnE9k+giVhBKDv7QRPgRUwt82ee3vTVGtavLZFBZp4SxqrrEJofJijb9K25IQ0urbcdQ2686MLn83GhgkPdfJxpY7j5L3DAQLWPHWunNIerBEZ7fkBLXee1SO1FimpQD3s/RYfYY//Zj7ccXS6C1BFDvc5Eo0L9QSGrTlYaw1SL6IyjgEdaTAwkQ8hDANvQ9z+o7Zvo4KqnhdWFUs65SoEVdLQKBgQC/bu1dTStRp6OFAIpQSdv/rpPE/nM724T56KyffM49HM1Cxx6QnDHx4+Ewo5oISGVUIsFm5K6r27BGzoAoutbCLMHQcmIfnZW+UUwqovKEP1S2/7rOYnFOqunqouoo1dsg8iN7Xnb0Lae8UZV1gu+1cBkjnph8GkqUDrMLLB1/uwKBgQC4XudQLus5xhEz6eu7R07qlm8zFLVkKpbSoTSNUsezM7uwHGDebdO6nKT34DuPwcjAPGzph/pVknliPCljt+KvwUooBKNMkQ0lZWsNvvZBbVfai7Toc0aIDW2f3V3Z5ivaVx362BHT7OUxIJ5f16glMTWUFXyPKwW9ce3uQLX/LwKBgHia4U571MPf8sRTf9Bvh/wAt7ZPfLgEaDWuYjskvSaBY8wjeN0wmsLDh9dF60A2pCgqsWAqyOUbRmaFqPaAJ9czrXOu7KTweivqOitOd63b3HpiiQWHvc0LHs4lj5LkkOajxrjt3dGeheO+HoRnVrAfjKcFPxpI0h2PWTu7smYLAoGAYc4Gi2S4aAeIbK+0275yQMPY7ZIYv7BQHiBiTm4RfiD9eek0Agrk/OPIJ66OKi60njXv2NrHk8mGFvSvSDTuTioNerkrH5z7ClGIvtwEqqSkrEzchUtRqS7mbp3yAXu227bHMqCYpIHQ+4TAPzuZ+VDniUz0rMY3302m2HL/mQUCgYAEfwbC0Vi6WfTzmmkMa7Ca5Pv5Hq4XBremJXw1V78cokagJYt/983Wvi8OFF+8fN95lScde6gs4e0T29thVPyKDc1v5kyFidOoMnQ0qVmnXqXaSXAElXSnqS3Fh6rjgFQt20EQ0M7GWsGthhEPhzebpnnsQtoAnZ2CHkYarSAISQ==";
    fn decode(v: &str) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD.decode(v).unwrap()
    }
    fn policy() -> Value {
        json!({"private_target_allowlist":[]})
    }
    fn bnpb_policy() -> Value {
        json!({"private_target_allowlist":[],"domain_suffix_allowlist":[{"root":"bnpb.go.id"}]})
    }
    #[test]
    fn bnpb_suffix_limits_addresses_names_and_ports() {
        let policy = bnpb_policy();
        for host in [
            "bnpb.go.id",
            "app.bnpb.go.id",
            "a.app.bnpb.go.id",
            "APP.BNPB.GO.ID.",
        ] {
            for raw in [
                "10.1.2.3",
                "172.16.0.1",
                "192.168.1.1",
                "fd12::1",
                "::ffff:10.1.2.3",
                "8.8.8.8",
            ] {
                for (scheme, port) in [("http", 80), ("https", 443)] {
                    assert!(
                        validate_addresses(host, port, scheme, &[raw.parse().unwrap()], &policy)
                            .is_ok(),
                        "{host} {raw}"
                    );
                }
            }
        }
        for host in [
            "evilbnpb.go.id",
            "bnpb.go.id.example.com",
            "10.1.2.3",
            "user:pass@bnpb.go.id",
            "other.example",
        ] {
            assert!(!domain_suffix_allowed(host, &policy), "{host}");
            assert!(
                validate_addresses(host, 443, "https", &["10.1.2.3".parse().unwrap()], &policy)
                    .is_err()
            );
        }
        for raw in [
            "127.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "169.254.169.254",
            "100.100.100.200",
            "168.63.129.16",
            "fd00:ec2::254",
            "0.0.0.0",
            "::",
            "224.0.0.1",
            "ff02::1",
            "fe80::1",
            "192.0.2.1",
            "2001:db8::1",
            "64:ff9b::a01:203",
        ] {
            assert!(
                validate_addresses(
                    "app.bnpb.go.id",
                    443,
                    "https",
                    &["10.1.2.3".parse().unwrap(), raw.parse().unwrap()],
                    &policy
                )
                .is_err(),
                "{raw}"
            );
        }
        for (scheme, port) in [("http", 443), ("https", 80), ("https", 8443), ("http", 22)] {
            assert!(
                validate_addresses(
                    "bnpb.go.id",
                    port,
                    scheme,
                    &["10.1.2.3".parse().unwrap()],
                    &policy
                )
                .is_err()
            );
        }
        assert!(validate_addresses("bnpb.go.id", 443, "https", &[], &policy).is_err());
        assert!(
            validate_addresses(
                "bnpb.go.id",
                443,
                "https",
                &["10.1.2.3".parse().unwrap(); 65],
                &policy
            )
            .is_err()
        );
        assert!(
            validate_addresses(
                "bnpb.go.id",
                443,
                "https",
                &["10.1.2.3".parse().unwrap()],
                &self::policy()
            )
            .is_err()
        );
    }
    #[tokio::test]
    async fn ttfb_ends_at_first_response_byte_before_headers_complete() {
        use tokio::io::AsyncReadExt;
        let (connection, mut peer) = tokio::io::duplex(4096);
        let server = tokio::spawn(async move {
            let mut request_byte = [0];
            peer.read_exact(&mut request_byte).await.unwrap();
            assert_eq!(request_byte, [b'G']);
            tokio::time::sleep(Duration::from_millis(35)).await;
            peer.write_all(b"H").await.unwrap();
            tokio::time::sleep(Duration::from_millis(180)).await;
            peer.write_all(b"TTP/1.1 204 No Content\r\n\r\n")
                .await
                .unwrap();
        });
        let url = Url::parse("http://fixture.example/").unwrap();
        let started = Instant::now();
        let mut ttfb = None;
        let (response, _guard) = request(connection, &url, Some(&mut ttfb), "identity")
            .await
            .unwrap();
        let complete_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(response.status(), 204);
        let first_byte_ms = ttfb.unwrap();
        assert!(first_byte_ms >= 25.0, "{first_byte_ms}");
        assert!(
            complete_ms - first_byte_ms >= 90.0,
            "{first_byte_ms} / {complete_ms}"
        );
        server.await.unwrap();

        let (connection, mut peer) = tokio::io::duplex(4096);
        let server = tokio::spawn(async move {
            let mut request_byte = [0];
            peer.read_exact(&mut request_byte).await.unwrap();
            peer.shutdown().await.unwrap();
        });
        let mut missing = None;
        assert!(
            request(connection, &url, Some(&mut missing), "identity")
                .await
                .is_err()
        );
        assert_eq!(missing, None);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn stage_timings_distinguish_measured_and_skipped_operations() {
        for (response, trusted, measured) in [
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".as_slice(),
                true,
                [true, true],
            ),
            (
                b"HTTP/1.1 204 No Content\r\n\r\n".as_slice(),
                true,
                [true, false],
            ),
            (b"".as_slice(), false, [false, false]),
        ] {
            let (checker, _, task) = fixture(response.to_vec(), trusted, false).await;
            let result = checker
                .check(
                    "fixture.example",
                    &policy(),
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            let times = &result["evidence"]["timings_ms"];
            assert!(times["dns_ms"].is_null(), "{times}");
            let total = times["total_ms"].as_f64().unwrap();
            assert_eq!(times["total_ms"], result["evidence"]["total_duration_ms"]);
            for key in ["tcp_ms", "tls_ms"] {
                assert!(
                    times[key]
                        .as_f64()
                        .is_some_and(|ms| ms > 0.0 && ms <= total),
                    "{times}"
                );
            }
            for (key, measured) in ["ttfb_ms", "download_ms"].into_iter().zip(measured) {
                if measured {
                    assert!(
                        times[key]
                            .as_f64()
                            .is_some_and(|ms| ms > 0.0 && ms <= total),
                        "{times}"
                    );
                } else {
                    assert!(times[key].is_null(), "{times}");
                }
            }
            task.abort();
        }
        let mut dns = None;
        let _ = resolve(
            &Url::parse("http://127.0.0.1/").unwrap(),
            &policy(),
            Some(&mut dns),
        )
        .await;
        assert!(dns.is_none());
        let _ = resolve(
            &Url::parse("http://localhost/").unwrap(),
            &policy(),
            Some(&mut dns),
        )
        .await;
        assert!(dns.is_some_and(|ms| ms > 0.0));
    }

    #[tokio::test]
    async fn bnpb_http_fallback_redirect_dns_rotation_and_pinning() {
        let (mut checker, _, tls_task) = NetworkChecker::test_fixture().await;
        checker.fixture.as_mut().unwrap().0 = vec!["10.1.2.3".parse().unwrap()];
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        checker.fixture_http = Some(listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let count = requests.clone();
        let server = tokio::spawn(async move {
            loop {
                let (mut tcp, _) = listener.accept().await.unwrap();
                let mut buffer = [0u8; 4096];
                let n = tcp.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..n]);
                count.fetch_add(1, Ordering::SeqCst);
                let response = if request.contains("host: app.bnpb.go.id") {
                    "HTTP/1.1 302 Found\r\nLocation: http://other.bnpb.go.id/\r\nContent-Length: 0\r\n\r\n"
                } else if request.contains("host: escape.bnpb.go.id") {
                    "HTTP/1.1 302 Found\r\nLocation: http://outside.example/\r\nContent-Length: 0\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok"
                };
                tcp.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let policy = bnpb_policy();
        checker.admit("app.bnpb.go.id", &policy, 443).await.unwrap();
        let result = checker
            .check(
                "app.bnpb.go.id",
                &policy,
                Duration::from_secs(3),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["http"]["online"], true, "{result}");
        assert_eq!(result["http"]["redirect_count"], 1);
        assert_eq!(result["evidence"]["approved_ip"], "10.1.2.3");
        assert_eq!(result["ssl"]["verified"], false);
        checker.fixture.as_mut().unwrap().0 = vec!["192.168.2.3".parse().unwrap()];
        let mut result = empty_result("other.bnpb.go.id");
        checker
            .fetch(
                Url::parse("http://other.bnpb.go.id/").unwrap(),
                &policy,
                &mut result,
                &mut HttpTimings::default(),
            )
            .await
            .unwrap();
        assert_eq!(result["evidence"]["approved_ip"], "192.168.2.3");
        let before = requests.load(Ordering::SeqCst);
        assert_eq!(
            checker
                .fetch(
                    Url::parse("http://escape.bnpb.go.id/").unwrap(),
                    &policy,
                    &mut result,
                    &mut HttpTimings::default(),
                )
                .await
                .unwrap_err(),
            "TARGET_NOT_ALLOWED"
        );
        assert_eq!(requests.load(Ordering::SeqCst), before + 1);
        checker.fixture_rebind = true;
        assert!(
            checker
                .plan(&Url::parse("http://other.bnpb.go.id/").unwrap(), &policy)
                .await
                .is_err()
        );
        assert!(
            checker
                .plan(
                    &Url::parse("http://user:pass@bnpb.go.id/").unwrap(),
                    &policy
                )
                .await
                .is_err()
        );
        assert!(
            checker
                .security_port("app.bnpb.go.id", 22, &policy)
                .await
                .is_err()
        );
        tls_task.abort();
        server.abort();
    }
    #[test]
    fn address_policy_denies_mixed_mapped_metadata_and_special_use() {
        let p = policy();
        let public = "8.8.8.8".parse().unwrap();
        assert!(validate_addresses("fixture.example", 443, "https", &[public], &p).is_ok());
        for raw in [
            "127.0.0.1",
            "::ffff:127.0.0.1",
            "169.254.169.254",
            "100.100.100.200",
            "168.63.129.16",
            "fd00:ec2::254",
            "0.0.0.0",
            "224.0.0.1",
            "192.0.2.1",
            "2001:db8::1",
            "64:ff9b::808:808",
            "fc00::1",
            "::1",
            "fe80::1",
        ] {
            assert_eq!(
                validate_addresses(
                    "fixture.example",
                    443,
                    "https",
                    &[public, raw.parse().unwrap()],
                    &p
                )
                .unwrap_err(),
                "TARGET_NOT_ALLOWED",
                "{raw}"
            );
        }
        let private = json!({"private_target_allowlist":[{"host":"fixture.example","ports":[443],"schemes":["https"],"cidrs":["10.0.0.0/8","127.0.0.0/8"]}]});
        assert!(
            validate_addresses(
                "fixture.example",
                443,
                "https",
                &["10.1.2.3".parse().unwrap()],
                &private
            )
            .is_ok()
        );
        assert!(
            validate_addresses(
                "other.example",
                443,
                "https",
                &["10.1.2.3".parse().unwrap()],
                &private
            )
            .is_err()
        );
        assert!(
            validate_addresses(
                "fixture.example",
                80,
                "http",
                &["10.1.2.3".parse().unwrap()],
                &private
            )
            .is_err()
        );
        assert!(
            validate_addresses(
                "fixture.example",
                443,
                "https",
                &["127.0.0.1".parse().unwrap()],
                &private
            )
            .is_err()
        );
    }
    pub(super) async fn fixture(
        response: Vec<u8>,
        trusted: bool,
        slow: bool,
    ) -> (
        NetworkChecker,
        Arc<AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        fixture_with_identity(response, trusted, slow, decode(CERT), decode(KEY), None).await
    }

    pub(super) async fn fixture_with_identity(
        response: Vec<u8>,
        trusted: bool,
        slow: bool,
        cert: Vec<u8>,
        key: Vec<u8>,
        baseline_delay: Option<Duration>,
    ) -> (
        NetworkChecker,
        Arc<AtomicUsize>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let cert = rustls::pki_types::CertificateDer::from(cert);
        let key = rustls::pki_types::PrivateKeyDer::Pkcs8(
            rustls::pki_types::PrivatePkcs8KeyDer::from(key),
        );
        let server = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.clone()], key)
        .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(server));
        let requests = Arc::new(AtomicUsize::new(0));
        let requests2 = requests.clone();
        let task = tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    break;
                };
                let acceptor = acceptor.clone();
                let response = response.clone();
                let requests = requests2.clone();
                tokio::spawn(async move {
                    if let Ok(mut tls) = acceptor.accept(tcp).await {
                        if baseline_delay.is_none() {
                            assert_eq!(tls.get_ref().1.server_name(), Some("fixture.example"));
                        }
                        let mut raw = [0u8; 8192];
                        if let Ok(Ok(n)) =
                            tokio::time::timeout(Duration::from_millis(300), tls.read(&mut raw))
                                .await
                            && n > 0
                        {
                            requests.fetch_add(1, Ordering::SeqCst);
                            let request = String::from_utf8_lossy(&raw[..n]);
                            if let Some(delay) = baseline_delay {
                                tokio::time::sleep(delay).await;
                            } else {
                                assert!(request.contains("host: fixture.example"), "{request}");
                            }
                            let _ = tls.write_all(&response).await;
                            if slow {
                                tokio::time::sleep(Duration::from_secs(7)).await;
                            }
                        }
                    }
                });
            }
        });
        let mut checker = NetworkChecker::new();
        checker.fixture = Some((vec!["8.8.8.8".parse().unwrap()], address));
        if trusted {
            let mut roots = RootCertStore::empty();
            roots.add(cert).unwrap();
            checker.tls = Arc::new(
                ClientConfig::builder_with_provider(Arc::new(
                    rustls::crypto::ring::default_provider(),
                ))
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth(),
            );
        }
        (checker, requests, task)
    }
    #[tokio::test]
    async fn transient_retry_revalidates_and_respects_absolute_deadline() {
        let (checker, requests, task) = NetworkChecker::test_fixture().await;
        checker.fixture_connect_failures.store(1, Ordering::SeqCst);
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["http"]["online"], true, "{result}");
        assert_eq!(result["evidence"]["http_attempts"], 2);
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        assert_eq!(checker.fixture_lookups.load(Ordering::SeqCst), 2);
        assert_eq!(checker.active_probes(), 0);
        checker.fixture_connect_failures.store(3, Ordering::SeqCst);
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "CONNECT_FAILED");
        assert_eq!(checker.fixture_connect_failures.load(Ordering::SeqCst), 1);
        assert_eq!(checker.active_probes(), 0);
        checker.fixture_connect_failures.store(3, Ordering::SeqCst);
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_millis(30),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "DEADLINE_EXCEEDED");
        assert_eq!(checker.fixture_connect_failures.load(Ordering::SeqCst), 2);
        assert_eq!(checker.active_probes(), 0);
        task.abort();
        let (mut checker, requests, task) = NetworkChecker::test_fixture().await;
        checker.fixture_rebind = true;
        checker.fixture_connect_failures.store(1, Ordering::SeqCst);
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "TARGET_NOT_ALLOWED");
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        assert_eq!(checker.fixture_lookups.load(Ordering::SeqCst), 2);
        assert_eq!(checker.active_probes(), 0);
        task.abort();
    }
    #[test]
    fn exact_private_rules_take_precedence_and_dns_queries_are_qualified() {
        let mut policy = bnpb_policy();
        policy["private_target_allowlist"] = json!([{
            "host":"app.bnpb.go.id","ports":[443],"schemes":["https"],"cidrs":["10.20.0.0/16"]
        }]);
        let permitted = "10.20.0.7".parse().unwrap();
        for (host, port, scheme, address, allowed) in [
            ("APP.BNPB.GO.ID.", 443, "https", "::ffff:10.20.0.7", true),
            ("app.bnpb.go.id", 443, "https", "10.21.0.7", false),
            ("app.bnpb.go.id", 443, "https", "8.8.8.8", false),
            ("app.bnpb.go.id", 80, "http", "10.20.0.7", false),
            ("app.bnpb.go.id", 8443, "https", "10.20.0.7", false),
            ("other.bnpb.go.id", 443, "https", "10.21.0.7", true),
            ("fixture.example", 443, "https", "10.20.0.7", false),
        ] {
            assert_eq!(
                validate_addresses(host, port, scheme, &[address.parse().unwrap()], &policy)
                    .is_ok(),
                allowed
            );
        }
        assert_eq!(
            validate_addresses(
                "app.bnpb.go.id",
                443,
                "https",
                &[permitted, "10.21.0.7".parse().unwrap()],
                &policy
            ),
            Err("TARGET_NOT_ALLOWED")
        );
        let wide = json!({"private_target_allowlist":[{"host":"fixture.example","ports":[443],
            "schemes":["https"],"cidrs":["::/0","0.0.0.0/0"]}]});
        for address in [
            "64:ff9b::c000:201",
            "64:ff9b:1::1",
            "2002:c000:201::1",
            "2001::1",
            "::192.0.2.1",
            "::ffff:127.0.0.1",
            "169.254.169.254",
        ] {
            assert_eq!(
                validate_addresses(
                    "fixture.example",
                    443,
                    "https",
                    &[address.parse().unwrap()],
                    &wide
                ),
                Err("TARGET_NOT_ALLOWED")
            );
        }
        assert_eq!(dns_query_name("app.bnpb.go.id"), "app.bnpb.go.id.");
        assert_eq!(dns_query_name("fixture"), "fixture");
    }

    #[tokio::test]
    async fn private_policy_is_consistent_for_alternate_endpoints_and_diagnostics() {
        let (mut checker, requests, task) = fixture(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec(),
            true,
            false,
        )
        .await;
        checker.fixture.as_mut().unwrap().0 = vec!["10.20.0.7".parse().unwrap()];
        let host = "fixture.example";
        let endpoint = Url::parse("https://fixture.example:8443/health").unwrap();
        let mut policy = json!({"private_target_allowlist":[{"host":host,"ports":[443],
            "schemes":["https"],"cidrs":["10.20.0.0/16"]}]});

        assert!(checker.admit(host, &policy, 443).await.is_ok());
        assert_eq!(
            checker.admit(host, &policy, 8443).await,
            Err("TARGET_NOT_ALLOWED")
        );
        let result = checker
            .check(
                host,
                &policy,
                Duration::from_secs(4),
                8443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["http"]["status_code"], 200);
        assert_eq!(result["evidence"]["ssl_error_code"], "TARGET_NOT_ALLOWED");
        assert_eq!(requests.load(Ordering::SeqCst), 1);

        checker.fixture_connect_failures.store(1, Ordering::SeqCst);
        assert_eq!(
            checker
                .security_fetch(endpoint.clone(), &policy)
                .await
                .unwrap_err(),
            "TARGET_NOT_ALLOWED"
        );
        assert_eq!(
            checker
                .security_content(endpoint.clone(), &policy)
                .await
                .unwrap_err(),
            "TARGET_NOT_ALLOWED"
        );
        assert_eq!(
            checker.security_port(host, 8443, &policy).await,
            Err("TARGET_NOT_ALLOWED")
        );
        assert_eq!(
            checker.security_tls(host, &json!({})).await["error"],
            "TARGET_NOT_ALLOWED"
        );
        assert_eq!(
            checker.fixture_connect_failures.swap(0, Ordering::SeqCst),
            1,
            "denials performed no dial"
        );

        policy["private_target_allowlist"][0]["ports"] = json!([443, 8443]);
        assert!(checker.admit(host, &policy, 8443).await.is_ok());
        assert_eq!(
            checker.security_content(endpoint, &policy).await.unwrap()["body"],
            "ok"
        );
        assert_eq!(checker.security_port(host, 8443, &policy).await, Ok(true));
        assert_eq!(checker.security_tls(host, &policy).await["verified"], true);
        task.abort();
    }

    #[test]
    fn cross_host_http_fallback_needs_destination_permission() {
        let mut policy = json!({"allow_http_fallback":true,"private_target_allowlist":[{
            "host":"other.fixture.example","ports":[80],"schemes":["http"],"cidrs":["10.20.0.0/16"]
        }]});
        assert!(http_downgrade_allowed(
            "fixture.example",
            "fixture.example",
            80,
            &policy
        ));
        assert!(http_downgrade_allowed(
            "fixture.example",
            "other.fixture.example",
            80,
            &policy
        ));
        assert!(!http_downgrade_allowed(
            "fixture.example",
            "other.fixture.example",
            8080,
            &policy
        ));
        assert!(!http_downgrade_allowed(
            "fixture.example",
            "third.fixture.example",
            80,
            &policy
        ));
        policy["allow_http_fallback"] = json!(false);
        assert!(!http_downgrade_allowed(
            "fixture.example",
            "other.fixture.example",
            80,
            &policy
        ));
    }

    #[tokio::test]
    async fn validates_final_url_and_caps_sanitized_redirect_chain() {
        let (mut checker, _, tls_task) = NetworkChecker::test_fixture().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        checker.fixture_http = Some(listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let count = requests.clone();
        let server = tokio::spawn(async move {
            loop {
                let (mut tcp, _) = listener.accept().await.unwrap();
                let mut buf = [0; 4096];
                let read = tcp.read(&mut buf).await.unwrap();
                let request = std::str::from_utf8(&buf[..read]).unwrap();
                let path = request.split_whitespace().nth(1).unwrap();
                count.fetch_add(1, Ordering::SeqCst);
                let location = match path {
                    "/" => {
                        Some("http://next.fixture.example/private-fixture-step?key=fixture-secret")
                    }
                    "/private-fixture-step?key=fixture-secret" => {
                        Some("/private-fixture-end?sid=fixture-secret")
                    }
                    "/limit/0" => Some("/limit/1"),
                    "/limit/1" => Some("/limit/2"),
                    "/limit/2" => Some("/limit/3"),
                    "/limit/3" => Some("/limit/4"),
                    _ => None,
                };
                let response = match location {
                    Some(location) => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n"
                    ),
                    None => "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".to_owned(),
                };
                tcp.write_all(response.as_bytes()).await.unwrap();
            }
        });
        for (expected, validation, online) in [
            (None, Value::Null, true),
            (
                Some("http://NEXT.fixture.example:80/private-fixture-end"),
                json!("matched"),
                true,
            ),
            (
                Some("http://next.fixture.example/somewhere-else"),
                json!("mismatch"),
                false,
            ),
            (
                Some("https://next.fixture.example/private-fixture-end"),
                json!("mismatch"),
                false,
            ),
            (
                Some("http://next.fixture.example:8080/private-fixture-end"),
                json!("mismatch"),
                false,
            ),
        ] {
            let mut policy = policy();
            policy["expected_http_final_url"] = json!(expected);
            let mut result = empty_result("fixture.example");
            checker
                .fetch_once(
                    Url::parse("http://fixture.example/").unwrap(),
                    &policy,
                    &mut result,
                    &mut HttpTimings::default(),
                )
                .await
                .unwrap();
            assert_eq!(result["http"]["status_code"], 200);
            assert_eq!(result["http"]["online"], online);
            assert_eq!(result["http"]["final_url_validation"], validation);
            assert_eq!(result["http"]["redirect_count"], 2);
            assert_eq!(
                result["http"]["redirect_chain"],
                json!(["http://fixture.example/", "http://next.fixture.example/"])
            );
            assert_eq!(result["http"]["final_url"], "http://next.fixture.example/");
            assert_eq!(
                result["_redirect_destination"],
                json!(crate::redirect_destination::Destination::new(
                    "http://next.fixture.example/".into(),
                    "/private-fixture-end",
                    true,
                ))
            );
            assert!(!result.to_string().contains("private-fixture"));
            assert!(!result.to_string().contains("fixture-secret"));
        }

        let before = requests.load(Ordering::SeqCst);
        let mut policy = policy();
        policy["expected_http_final_url"] = json!("http://fixture.example/limit/4");
        let mut result = empty_result("fixture.example");
        let error = checker
            .fetch_once(
                Url::parse("http://fixture.example/limit/0").unwrap(),
                &policy,
                &mut result,
                &mut HttpTimings::default(),
            )
            .await
            .unwrap_err();
        assert_eq!(error, "REDIRECT_LIMIT");
        assert!(result.get("_redirect_destination").is_none());
        assert!(result.get("_http_headers").is_none());
        assert_eq!(requests.load(Ordering::SeqCst) - before, 4);
        assert_eq!(result["http"]["redirect_count"], 3);
        assert_eq!(
            result["http"]["redirect_chain"],
            json!(vec!["http://fixture.example/"; 3])
        );
        assert_eq!(result["http"]["final_url_validation"], "incomplete");
        assert_eq!(result["http"]["online"], false);
        server.abort();
        tls_task.abort();
    }

    #[tokio::test]
    async fn private_redirects_require_their_own_authority_and_port() {
        for (destination, error, lookups) in [
            (
                "https://fixture.example:8443/health",
                "TARGET_NOT_ALLOWED",
                2,
            ),
            (
                "https://sibling.fixture.example/health",
                "TARGET_NOT_ALLOWED",
                2,
            ),
            (
                "http://sibling.fixture.example/health",
                "HTTPS_DOWNGRADE_DENIED",
                1,
            ),
        ] {
            let (mut checker, requests, task) = fixture(
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {destination}\r\nContent-Length: 0\r\n\r\n"
                )
                .into_bytes(),
                true,
                false,
            )
            .await;
            checker.fixture.as_mut().unwrap().0 = vec!["10.20.0.7".parse().unwrap()];
            let policy = json!({"allow_http_fallback":true,"private_target_allowlist":[{
                "host":"fixture.example","ports":[443],"schemes":["https"],"cidrs":["10.20.0.0/16"]
            }]});
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["evidence"]["error_code"], error);
            assert_eq!(result["http"]["online"], false);
            assert_eq!(checker.fixture_lookups.load(Ordering::SeqCst), lookups);
            assert_eq!(requests.load(Ordering::SeqCst), 1);
            task.abort();
        }
    }

    #[tokio::test]
    async fn private_tls_diagnostic_reuses_the_approved_address_without_http() {
        let (mut checker, requests, task) = fixture(Vec::new(), false, false).await;
        checker.fixture.as_mut().unwrap().0 = vec!["10.20.0.7".parse().unwrap()];
        checker.fixture_rebind = true;
        let policy = json!({"private_target_allowlist":[{
            "host":"fixture.example","ports":[443],"schemes":["https"],"cidrs":["10.20.0.0/16"]
        }]});
        let result = checker.security_tls("fixture.example", &policy).await;
        assert_eq!(result["error"], "TLS_VERIFICATION_FAILED");
        assert_eq!(result["verified"], false);
        assert!(result["subject"].as_str().is_some());
        assert_eq!(checker.fixture_lookups.load(Ordering::SeqCst), 1);
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        task.abort();
    }

    #[tokio::test]
    async fn tls_invalid_is_diagnostic_without_unverified_http() {
        let (checker, requests, task) = fixture(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec(),
            false,
            false,
        )
        .await;
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(3),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "TLS_VERIFICATION_FAILED");
        assert_eq!(result["ssl"]["verified"], false);
        assert_eq!(result["ssl"]["valid"], false);
        assert!(result["ssl"]["subject"].as_str().is_some());
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        task.abort();
    }
    #[tokio::test]
    async fn verified_http_ttfb_body_cap_redirect_and_deadline() {
        for (response, expected) in [
            (
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nSet-Cookie: SECRET\r\n\r\nok"
                    .to_vec(),
                "ok",
            ),
            (
                b"HTTP/1.1 302 Found\r\nLocation: https://127.0.0.1/\r\nContent-Length: 0\r\n\r\n"
                    .to_vec(),
                "TARGET_NOT_ALLOWED",
            ),
            (
                b"HTTP/1.1 302 Found\r\nLocation: /\r\nContent-Length: 0\r\n\r\n".to_vec(),
                "REDIRECT_LOOP",
            ),
            (
                {
                    let mut v = b"HTTP/1.1 200 OK\r\nContent-Length: 2000000\r\n\r\n".to_vec();
                    v.extend(vec![b'a'; BODY_CAP + 100000]);
                    v
                },
                "BODY_LIMIT_OR_ENCODING",
            ),
            (
                {
                    let mut v = b"HTTP/1.1 200 OK\r\nX-Large: ".to_vec();
                    v.extend(vec![b'a'; 40000]);
                    v.extend(b"\r\nContent-Length: 0\r\n\r\n");
                    v
                },
                "HEADER_LIMIT_OR_PROTOCOL",
            ),
        ] {
            let (checker, requests, task) = fixture(response, true, false).await;
            let result = checker
                .check(
                    "fixture.example",
                    &policy(),
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            if expected == "ok" {
                assert_eq!(result["http"]["status_code"], 404);
                assert_eq!(result["http"]["online"], true);
                assert_eq!(result["ssl"]["verified"], true);
                assert_eq!(
                    result["ssl"]["serial_number"],
                    "7FF41BE2A49D703DF4CAACE57EAE0B5F84CD0544"
                );
                assert!(!result.to_string().contains("SECRET"));
                assert!(result["http"]["latency_ms"].as_f64().unwrap() > 0.0);
            } else {
                assert_eq!(result["evidence"]["error_code"], expected, "{result}");
            }
            assert!(requests.load(Ordering::SeqCst) <= 1);
            task.abort();
        }
        let (checker, _, task) = fixture(
            b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nx".to_vec(),
            true,
            true,
        )
        .await;
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_millis(150),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "DEADLINE_EXCEEDED");
        assert_eq!(result["http"]["online"], true);
        task.abort();
    }
    #[tokio::test]
    async fn response_size_limits_distinguish_complete_and_partial_bodies() {
        for (expected_length, payload, minimum, maximum, status, actual, online) in [
            (0, "", Some(0), Some(0), "matched", Some(0), true),
            (3, "abc", Some(3), Some(3), "matched", Some(3), true),
            (3, "abc", Some(4), None, "below_minimum", Some(3), false),
            (3, "abc", None, Some(2), "above_maximum", Some(3), false),
            (15, "abc", Some(4), Some(4), "incomplete", None, true),
            (15, "abc", None, Some(2), "above_maximum", None, false),
        ] {
            let raw =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {expected_length}\r\n\r\n{payload}");
            let (checker, _, task) = fixture(raw.into_bytes(), true, false).await;
            let mut policy = policy();
            policy["min_response_size_bytes"] = json!(minimum);
            policy["max_response_size_bytes"] = json!(maximum);
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], 200);
            assert_eq!(result["http"]["response_size_validation"], status);
            assert_eq!(result["http"]["response_size_actual_bytes"], json!(actual));
            assert_eq!(result["http"]["response_size_read_bytes"], payload.len());
            assert_eq!(result["evidence"]["body_truncated"], actual.is_none());
            assert_eq!(result["http"]["online"], online);
            task.abort();
        }
    }

    #[tokio::test]
    async fn required_http_keyword_checks_complete_decoded_body() {
        let keyword = "Siap ✓";
        let mut crossing = vec![b'x'; 8191];
        crossing.extend_from_slice(keyword.as_bytes());
        let cases = [
            (
                crossing,
                8191 + keyword.len(),
                200,
                Some(keyword),
                "matched",
                true,
            ),
            (b"siap".to_vec(), 4, 200, Some(keyword), "missing", false),
            (
                keyword.as_bytes().to_vec(),
                keyword.len() + 10,
                200,
                Some(keyword),
                "incomplete",
                false,
            ),
            (
                keyword.as_bytes().to_vec(),
                keyword.len(),
                503,
                Some(keyword),
                "matched",
                false,
            ),
            (b"other".to_vec(), 5, 200, None, "", true),
        ];
        for (body, declared_size, status, configured, validation, online) in cases {
            let mut response =
                format!("HTTP/1.1 {status} Test\r\nContent-Length: {declared_size}\r\n\r\n")
                    .into_bytes();
            response.extend_from_slice(&body);
            let (checker, _, task) = fixture(response, true, false).await;
            let mut policy = policy();
            policy["required_http_keyword"] = json!(configured);
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(2),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], status);
            assert_eq!(result["http"]["online"], online);
            assert_eq!(
                result["http"]["keyword_validation"].as_str().unwrap_or(""),
                validation
            );
            assert!(!result.to_string().contains(keyword));
            if validation == "incomplete" {
                assert_eq!(result["evidence"]["body_truncated"], true);
            }
            task.abort();
        }
    }

    #[tokio::test]
    async fn forbidden_keyword_reports_presence_without_copying_body_to_observation() {
        let keyword = "Halaman terlarang ✓";
        let marker = "fixture-page-private-section";
        let mut crossing = vec![b'x'; 8191];
        crossing.extend_from_slice(format!("{keyword} {marker}").as_bytes());
        let detected_body = format!("{keyword} {marker}").into_bytes();
        let clear_body = format!("halaman terlarang ✓ {marker}").into_bytes();
        let cases = [
            (crossing, false, Some(marker), "detected", false),
            (detected_body, true, None, "detected", false),
            (clear_body.clone(), false, Some(marker), "clear", true),
            (
                clear_body.clone(),
                false,
                Some("required-but-absent"),
                "clear",
                false,
            ),
            (clear_body, true, None, "incomplete", false),
        ];
        for (body, truncated, required, validation, online) in cases {
            let declared = body.len() + usize::from(truncated) * 10;
            let mut response =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\n\r\n").into_bytes();
            response.extend_from_slice(&body);
            let (checker, _, task) = fixture(response, true, false).await;
            let mut policy = policy();
            policy["required_http_keyword"] = json!(required);
            policy["forbidden_http_keyword"] = json!(keyword);
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(2),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], 200);
            assert_eq!(result["http"]["online"], online);
            assert_eq!(result["http"]["forbidden_keyword_validation"], validation);
            if truncated {
                assert_eq!(result["evidence"]["body_truncated"], true);
            }
            let serialized = result.to_string();
            assert!(!serialized.contains(keyword));
            assert!(!serialized.contains(marker));
            task.abort();
        }
    }

    #[tokio::test]
    async fn final_http_response_captures_only_allowlisted_safe_headers() {
        let response = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nStrict-Transport-Security: max-age=60\r\nContent-Security-Policy: script-src 'nonce-fixture-sensitive'\r\nSet-Cookie: session=fixture-cookie\r\nX-Internal: fixture-private\r\nContent-Length: 0\r\n\r\n";
        let (checker, requests, task) = fixture(response.to_vec(), true, false).await;
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(3),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["http"]["status_code"], 200);
        assert_eq!(
            result["_http_headers"]["strict-transport-security"]["display"],
            "max-age=60"
        );
        assert_eq!(
            result["_http_headers"]["content-security-policy"]["display"],
            "present"
        );
        assert!(result["_http_headers"].get("set-cookie").is_none());
        assert!(result["_http_headers"].get("x-internal").is_none());
        assert!(!result.to_string().contains("fixture-sensitive"));
        assert!(!result.to_string().contains("fixture-cookie"));
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        task.abort();
    }

    #[tokio::test]
    async fn stable_elements_share_the_title_parse_and_skip_partial_responses() {
        let body = "<title>Status</title><p id=notice>synthetic-private-element</p><p>synthetic-private-outside</p>";
        for incomplete in [false, true] {
            let length = body.len() + if incomplete { 10 } else { 0 };
            let raw = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {length}\r\n\r\n{body}"
            );
            let (checker, requests, task) = fixture(raw.into_bytes(), true, false).await;
            let mut policy = policy();
            policy["stable_html_selectors"] = json!(["#notice", "footer"]);
            policy["expected_http_title"] = json!("Status");
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(requests.load(Ordering::SeqCst), 1);
            assert!(!result.to_string().contains("synthetic-private"));
            if incomplete {
                assert_eq!(
                    result["http"]["content_elements"][0]["status"],
                    "incomplete"
                );
                assert!(result.get("_html_element_fingerprints").is_none());
            } else {
                assert_eq!(result["http"]["title_validation"], "matched");
                assert_eq!(result["http"]["content_elements"][0]["status"], "observed");
                assert_eq!(result["http"]["content_elements"][1]["status"], "missing");
                assert_eq!(
                    result["_html_element_fingerprints"][0]
                        .as_str()
                        .unwrap()
                        .len(),
                    64
                );
                assert!(result["_html_element_fingerprints"][1].is_null());
            }
            task.abort();
        }
    }

    #[tokio::test]
    async fn title_tracking_keeps_raw_title_private_and_preserves_exact_validation() {
        for (declared_length, expected_title, status) in [
            (32, None, "observed"),
            (32, Some("Status 99"), "observed"),
            (100, None, "incomplete"),
        ] {
            let body = "<title>Private Status 12</title>";
            assert_eq!(body.len(), 32);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {declared_length}\r\n\r\n{body}"
            );
            let (checker, _, task) = fixture(response.into_bytes(), true, false).await;
            let mut policy = policy();
            policy["http_title_tracking"] = json!([r"\d+"]);
            policy["expected_http_title"] = json!(expected_title);
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["title_comparison"]["status"], status);
            assert_eq!(
                result["_title_fingerprint"].is_string(),
                status == "observed"
            );
            assert_eq!(result["http"]["online"], expected_title.is_none());
            if expected_title.is_some() {
                assert_eq!(result["http"]["title_validation"], "mismatch");
            }
            assert!(!result.to_string().contains("Private Status"));
            task.abort();
        }
    }

    #[tokio::test]
    async fn html_title_check_uses_complete_responses_and_preserves_other_rules() {
        let body = b"<title>  Caf\xe9 &amp;   Health </title><p>private fixture text</p>";
        let cases = [
            (Some("Café & Health"), false, None, "matched", true),
            (Some("Unexpected"), false, None, "mismatch", false),
            (Some("Café & Health"), true, None, "incomplete", false),
            (
                Some("Café & Health"),
                false,
                Some("absent keyword"),
                "matched",
                false,
            ),
            (None, true, None, "", true),
        ];
        for (expected, truncated, required, validation, online) in cases {
            let declared = body.len() + usize::from(truncated) * 10;
            let mut response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=windows-1252\r\nContent-Length: {declared}\r\n\r\n"
            ).into_bytes();
            response.extend_from_slice(body);
            let (checker, _, task) = fixture(response, true, false).await;
            let mut policy = policy();
            policy["expected_http_title"] = json!(expected);
            policy["required_http_keyword"] = json!(required);
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(2),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], 200);
            assert_eq!(result["http"]["online"], online);
            assert_eq!(
                result["http"]["title_validation"].as_str().unwrap_or(""),
                validation
            );
            let serialized = result.to_string();
            assert!(!serialized.contains("Café & Health"));
            assert!(!serialized.contains("private fixture text"));
            task.abort();
        }
    }

    #[tokio::test]
    async fn compressed_bomb_rebinding_and_permit_cancellation_are_bounded() {
        let mut compressed = decode(
            "H4sIAAAAAAACE+3BAQ0AAADCoNqPbw8HFAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA8GOwNKZCBOEAA=",
        );
        let mut members = decode("H4sIAAAAAAACA8vPBgBH3dx5AgAAAA==");
        members.append(&mut compressed);
        let compressed = members;
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",
            compressed.len()
        )
        .into_bytes();
        response.extend(compressed);
        let (checker, _, task) = fixture(response, true, false).await;
        let mut keyword_policy = policy();
        keyword_policy["required_http_keyword"] = json!("ok");
        keyword_policy["forbidden_http_keyword"] = json!("ok");
        let result = checker
            .check(
                "fixture.example",
                &keyword_policy,
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "BODY_TOO_LARGE");
        assert_eq!(result["evidence"]["body_truncated"], true);
        assert_eq!(result["http"]["response_size_bytes"], BODY_CAP);
        assert!(result["http"]["response_size_actual_bytes"].is_null());
        assert_eq!(result["http"]["response_size_read_bytes"], BODY_CAP + 1);
        assert_eq!(result["http"]["keyword_validation"], "incomplete");
        assert_eq!(result["http"]["forbidden_keyword_validation"], "detected");
        assert_eq!(result["http"]["online"], false);
        assert_eq!(checker.active_probes(), 0);
        task.abort();
        let (mut checker, requests, task) = NetworkChecker::test_fixture().await;
        checker.fixture_rebind = true;
        checker
            .admit("fixture.example", &policy(), 443)
            .await
            .unwrap();
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "TARGET_NOT_ALLOWED");
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        assert_eq!(checker.fixture_lookups.load(Ordering::SeqCst), 2);
        task.abort();
        let (checker, requests, task) = NetworkChecker::test_fixture().await;
        let permit = checker.permits.acquire_many(16).await.unwrap();
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_millis(30),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "DEADLINE_EXCEEDED");
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(2),
                443,
                cancel,
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "CANCELLED");
        drop(permit);
        assert_eq!(checker.active_probes(), 0);
        assert_eq!(checker.low.available_permits(), 4);
        task.abort();
    }
    #[tokio::test]
    async fn accepted_http_codes_override_legacy_policy_and_preserve_actual_status() {
        for (accepted_codes, online, mismatch) in [
            (json!(null), true, Value::Null),
            (json!([200, 404]), true, json!(false)),
            (json!([200, 204]), false, json!(true)),
        ] {
            let (checker, _, task) = fixture(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
                true,
                false,
            )
            .await;
            let mut policy = policy();
            policy["accepted_http_status_codes"] = accepted_codes;
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(2),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], 404);
            assert_eq!(result["http"]["online"], online);
            assert_eq!(result["http"]["status_mismatch"], mismatch);
            task.abort();
        }
    }

    #[tokio::test]
    async fn json_endpoint_checks_mime_syntax_field_value_and_body_limit() {
        let policy_config = |required| {
            let mut policy = policy();
            policy["monitoring_endpoints"] = json!([{
                "path":"/api/health", "required":required,
                "json_validation":{"pointer":"/data/status","expected":"ok"}
            }]);
            policy
        };
        for (content_type, extra_headers, body, expected_error) in [
            (
                "Application/Problem+Json; charset=utf-8",
                "",
                r#"{"data":{"status":"ok","private":"fixture-private-value"}}"#.to_owned(),
                None,
            ),
            (
                "text/plain",
                "",
                r#"{"data":{"status":"ok"}}"#.to_owned(),
                Some("JSON_CONTENT_TYPE"),
            ),
            (
                "application/json",
                "Content-Encoding: gzip\r\n",
                "".to_owned(),
                Some("JSON_UNSUPPORTED_ENCODING"),
            ),
            (
                "application/json",
                "",
                r#"{"data":"#.to_owned(),
                Some("JSON_INVALID"),
            ),
            (
                "application/json",
                "",
                r#"{"data":{}}"#.to_owned(),
                Some("JSON_FIELD_MISSING"),
            ),
            (
                "application/json",
                "",
                r#"{"data":{"status":true}}"#.to_owned(),
                Some("JSON_VALUE_MISMATCH"),
            ),
            (
                "application/json",
                "",
                " ".repeat(JSON_ENDPOINT_CAP as usize + 1),
                Some("JSON_BODY_LIMIT"),
            ),
        ] {
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let (checker, requests, task) = fixture(response.into_bytes(), true, false).await;
            let policy = policy_config(true);
            let endpoints =
                crate::monitoring_endpoints::parse(&policy["monitoring_endpoints"]).unwrap();
            // Inspect the endpoint response separately so an invalid encoding cannot fail the primary request first.
            let (response, error) = checker
                .security_fetch_inner(
                    Url::parse("https://fixture.example/api/health").unwrap(),
                    &policy,
                    ResponseProbe::Json(endpoints[0].json_validation.as_ref().unwrap()),
                )
                .await
                .unwrap();
            assert_eq!(response, json!({"status_code":200}));
            assert_eq!(error, expected_error);
            assert_eq!(requests.load(Ordering::SeqCst), 1);
            task.abort();
        }

        let body = r#"{"data":{"status":"fixture-private-value"}}"#;
        let raw = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let (checker, requests, task) = fixture(raw.into_bytes(), true, false).await;
        for required in [false, true] {
            let result = checker
                .check(
                    "fixture.example",
                    &policy_config(required),
                    Duration::from_secs(3),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], 200);
            assert_eq!(result["http"]["online"], !required);
            assert_eq!(result["http"]["required_endpoint_failed"], required);
            assert_eq!(result["endpoints"][0]["status"], "failed");
            assert!(result["endpoints"][0]["duration_ms"].is_number());
            assert_eq!(result["endpoints"][0]["error"], "JSON_VALUE_MISMATCH");
            assert_eq!(result["endpoints"][0]["status_code"], 200);
            assert_eq!(result["endpoints"][0]["json_checked"], true);
            assert!(!result.to_string().contains("fixture-private-value"));
        }
        assert_eq!(requests.load(Ordering::SeqCst), 4);
        task.abort();
    }

    #[tokio::test]
    async fn endpoint_failures_only_affect_health_when_required_and_stay_within_probe_limit() {
        let (checker, requests, task) = fixture(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec(),
            true,
            false,
        )
        .await;
        for required in [false, true] {
            let mut policy = policy();
            policy["monitoring_endpoints"] = json!([
                {"path":"/a","required":required},
                {"path":"/b"},
                {"path":"/c"},
            ]);
            let result = checker
                .check(
                    "fixture.example",
                    &policy,
                    Duration::from_secs(4),
                    443,
                    CancellationToken::new(),
                )
                .await;
            assert_eq!(result["http"]["status_code"], 404);
            assert_eq!(result["http"]["online"], !required);
            assert_eq!(result["http"]["required_endpoint_failed"], required);
            for (endpoint, path) in result["endpoints"]
                .as_array()
                .unwrap()
                .iter()
                .zip(["/a", "/b", "/c"])
            {
                assert_eq!(endpoint["path"], path);
                assert_eq!(endpoint["status"], "failed");
                assert_eq!(endpoint["status_code"], 404);
            }
        }
        assert_eq!(requests.load(Ordering::SeqCst), 8);
        let mut policy = policy();
        policy["monitoring_endpoints"] = json!([{"path":"/health","required":true}]);
        let result = checker
            .check(
                "fixture.example",
                &policy,
                Duration::ZERO,
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["endpoints"][0]["status"], "skipped");
        assert_eq!(result["http"]["required_endpoint_failed"], false);
        assert_eq!(requests.load(Ordering::SeqCst), 8);
        task.abort();
    }

    #[tokio::test]
    async fn http_fallback_is_explicit_and_tls_port_observation_independent() {
        let (mut checker, requests, tls_task) =
            fixture(b"invalid HTTP response".to_vec(), false, false).await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        checker.fixture_http = Some(listener.local_addr().unwrap());
        let plain_count = Arc::new(AtomicUsize::new(0));
        let count = plain_count.clone();
        let http_task = tokio::spawn(async move {
            let (mut tcp, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 4096];
            let n = tcp.read(&mut buffer).await.unwrap();
            assert!(String::from_utf8_lossy(&buffer[..n]).contains("host: fixture.example"));
            count.fetch_add(1, Ordering::SeqCst);
            tcp.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\nok")
                .await
                .unwrap();
        });
        let mut policy = policy();
        policy["allow_http_fallback"] = json!(true);
        policy["health_policy"] = json!("healthy_2xx3xx");
        let result = checker
            .check(
                "fixture.example",
                &policy,
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["http"]["status_code"], 404);
        assert_eq!(result["evidence"]["https_handshake_failed"], true);
        assert!(result["evidence"]["timings_ms"]["tls_ms"].is_number());
        assert!(result["evidence"]["error_code"].is_null());
        assert_eq!(result["http"]["reachable"], true);
        assert_eq!(result["http"]["online"], false);
        assert_eq!(result["ssl"]["verified"], false);
        assert_eq!(plain_count.load(Ordering::SeqCst), 1);
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        http_task.await.unwrap();
        tls_task.abort();
        let (checker, requests, task) =
            fixture(b"invalid HTTP response".to_vec(), true, false).await;
        let mut policy = json!({});
        policy["private_target_allowlist"] = json!([{"host":"fixture.example","ports":[443,8443],"schemes":["https"],"cidrs":["8.8.8.8/32"]}]);
        let result = checker
            .check(
                "fixture.example",
                &policy,
                Duration::from_secs(2),
                8443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["http"]["error"], "HEADER_LIMIT_OR_PROTOCOL");
        assert!(result["evidence"]["https_handshake_failed"].is_null());
        assert_eq!(result["ssl"]["verified"], true);
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        task.abort();
    }
    #[tokio::test]
    async fn informational_headers_share_cap_and_bound_private_dns_binding() {
        let mut response =
            b"HTTP/1.1 103 Early Hints\r\nLink: </style.css>\r\n\r\nHTTP/1.1 200 OK\r\nX-Large: "
                .to_vec();
        response.extend(vec![b'x'; 40000]);
        response.extend(b"\r\nContent-Length: 0\r\n\r\n");
        let (checker, _, task) = fixture(response, true, false).await;
        let result = checker
            .check(
                "fixture.example",
                &policy(),
                Duration::from_secs(2),
                443,
                CancellationToken::new(),
            )
            .await;
        assert_eq!(result["evidence"]["error_code"], "HEADER_LIMIT_OR_PROTOCOL");
        task.abort();
        let p = json!({"private_target_allowlist":[{"host":"fixture.example","ports":[443],"schemes":["https"],"cidrs":["10.0.0.0/8","fd00::/8","168.63.129.16/32"]}]});
        for raw in ["fd00:ec2::254", "168.63.129.16"] {
            assert!(
                validate_addresses("fixture.example", 443, "https", &[raw.parse().unwrap()], &p)
                    .is_err()
            );
        }
        assert!(
            validate_addresses(
                "fixture.example",
                443,
                "https",
                &["10.0.0.1".parse().unwrap(), "8.8.8.8".parse().unwrap()],
                &p
            )
            .is_err()
        );
        assert!(
            validate_addresses(
                "fixture.example",
                443,
                "https",
                &vec!["8.8.8.8".parse().unwrap(); 65],
                &policy()
            )
            .is_err()
        );
    }
    #[tokio::test]
    async fn security_content_cap_and_redirect_nonfollowing() {
        let mut response = b"HTTP/1.1 200 OK\r\nContent-Length: 70000\r\n\r\n".to_vec();
        response.extend(vec![b'x'; 70000]);
        let (checker, _, task) = fixture(response, true, false).await;
        let result = checker
            .security_content(Url::parse("https://fixture.example/").unwrap(), &policy())
            .await
            .unwrap();
        assert_eq!(result["body_bytes_read"], 65536);
        assert_eq!(result["body_truncated"], true);
        assert_eq!(checker.active_probes(), 0);
        assert_eq!(checker.low.available_permits(), 4);
        task.abort();
        let (checker, requests, task) = fixture(
            b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1/\r\nContent-Length: 0\r\n\r\n"
                .to_vec(),
            true,
            false,
        )
        .await;
        let result = checker
            .security_content(Url::parse("https://fixture.example/").unwrap(), &policy())
            .await
            .unwrap();
        assert_eq!(result["status_code"], 302);
        assert_eq!(result["redirect_followed"], false);
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        task.abort();
    }
    #[tokio::test]
    async fn mixed_class_limits_preserve_monitor_floor_and_cancelled_permits() {
        async fn seen(counter: &AtomicUsize, expected: usize) {
            tokio::time::timeout(Duration::from_secs(4), async {
                while counter.load(Ordering::SeqCst) < expected {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
        }
        #[cfg(target_os = "linux")]
        fn physical_client_fds(port: u16) -> usize {
            let inodes: std::collections::HashSet<_> = std::fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(Result::ok)
                .filter_map(|e| std::fs::read_link(e.path()).ok())
                .filter_map(|p| p.to_str().map(str::to_owned))
                .filter_map(|p| {
                    p.strip_prefix("socket:[")
                        .and_then(|v| v.strip_suffix(']'))
                        .map(str::to_owned)
                })
                .collect();
            std::fs::read_to_string("/proc/self/net/tcp")
                .unwrap()
                .lines()
                .filter(|line| {
                    let columns: Vec<_> = line.split_whitespace().collect();
                    columns.len() > 9
                        && inodes.contains(columns[9])
                        && columns[2]
                            .rsplit(':')
                            .next()
                            .and_then(|v| u16::from_str_radix(v, 16).ok())
                            == Some(port)
                })
                .count()
        }
        let (checker, requests, server) = fixture(
            b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\nx".to_vec(),
            true,
            true,
        )
        .await;
        #[cfg(target_os = "linux")]
        let port = checker.fixture.as_ref().unwrap().1.port();
        let checker = Arc::new(checker);
        let mut tasks = Vec::new();
        let mut cancels = Vec::new();
        for _ in 0..4 {
            let c = checker.clone();
            let cancel = CancellationToken::new();
            cancels.push(cancel.clone());
            tasks.push(tokio::spawn(async move {
                c.check_priority(
                    "fixture.example",
                    &policy(),
                    Duration::from_secs(10),
                    443,
                    cancel,
                    true,
                )
                .await
            }));
        }
        seen(&requests, 4).await;
        assert_eq!(checker.low.available_permits(), 0);
        for _ in 0..12 {
            let c = checker.clone();
            let cancel = CancellationToken::new();
            cancels.push(cancel.clone());
            tasks.push(tokio::spawn(async move {
                c.check_priority(
                    "fixture.example",
                    &policy(),
                    Duration::from_secs(10),
                    443,
                    cancel,
                    false,
                )
                .await
            }));
        }
        seen(&requests, 16).await;
        assert_eq!(checker.active_probes(), 16);
        #[cfg(target_os = "linux")]
        assert_eq!(physical_client_fds(port), 16);
        let wait_start = Instant::now();
        let c = checker.clone();
        let late = CancellationToken::new();
        cancels.push(late.clone());
        tasks.push(tokio::spawn(async move {
            c.check_priority(
                "fixture.example",
                &policy(),
                Duration::from_secs(10),
                443,
                late,
                true,
            )
            .await
        }));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(requests.load(Ordering::SeqCst), 16);
        cancels[4].cancel();
        tokio::time::timeout(Duration::from_secs(2), async {
            while checker.active_probes() != 15 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let c = checker.clone();
        let replacement = CancellationToken::new();
        cancels.push(replacement.clone());
        tasks.push(tokio::spawn(async move {
            c.check_priority(
                "fixture.example",
                &policy(),
                Duration::from_secs(10),
                443,
                replacement,
                false,
            )
            .await
        }));
        seen(&requests, 17).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            requests.load(Ordering::SeqCst),
            17,
            "fifth low-priority operation must remain blocked while monitor uses freed global slot"
        );
        assert_eq!(checker.active_probes(), 16);
        cancels[0].cancel();
        seen(&requests, 18).await;
        let lower_wait = wait_start.elapsed();
        assert!(lower_wait >= Duration::from_millis(300));
        #[cfg(target_os = "linux")]
        assert_eq!(physical_client_fds(port), 16);
        for cancel in cancels {
            cancel.cancel();
        }
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(checker.active_probes(), 0);
        assert_eq!(checker.low.available_permits(), 4);
        println!(
            "PHASE10_CLASS_LIMITS high_reserved=12 low_cap=4 global=16 late_low_wait_seconds={} cancellation_restored_all=true",
            lower_wait.as_secs_f64()
        );
        server.abort();
    }
}
