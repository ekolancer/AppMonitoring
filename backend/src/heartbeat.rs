use crate::app::AppState;
use bytes::Bytes;
use http_body_util::Empty;
use hyper::{Request, client::conn::http1};
use hyper_util::rt::TokioIo;
use rustls::{
    ClientConfig, RootCertStore,
    pki_types::{CertificateDer, ServerName},
};
use std::{fs::File, io::Read, path::Path, sync::Arc, time::Duration};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use url::{Host, Position, Url};

const SEND_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_INTERVAL_SECONDS: u64 = 60;

fn read_config_file(path: &Path, limit: usize) -> Result<Vec<u8>, ()> {
    if !path.is_absolute() || !path.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(());
    }
    let mut contents = Vec::new();
    File::open(path)
        .map_err(|_| ())?
        .take(limit as u64 + 1)
        .read_to_end(&mut contents)
        .map_err(|_| ())?;
    if contents.is_empty() || contents.len() > limit {
        return Err(());
    }
    Ok(contents)
}

fn ping_url(value: &str) -> Result<Url, ()> {
    let value = value.trim();
    if value.len() > 2048 || value.chars().any(char::is_control) {
        return Err(());
    }
    let url = Url::parse(value).map_err(|_| ())?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.path() == "/"
    {
        return Err(());
    }
    Ok(url)
}

struct Heartbeat {
    url: Url,
    connector: TlsConnector,
    period: Duration,
}

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Sent,
    Unready,
    Failed,
}

impl Heartbeat {
    fn load() -> Result<Option<Self>, ()> {
        let Some(path) = std::env::var_os("APPMON_HEARTBEAT_URL_FILE") else {
            return Ok(None);
        };
        let value = read_config_file(Path::new(&path), 2048)?;
        let url = ping_url(std::str::from_utf8(&value).map_err(|_| ())?)?;
        let seconds = match std::env::var_os("APPMON_HEARTBEAT_INTERVAL_SECONDS") {
            None => DEFAULT_INTERVAL_SECONDS,
            Some(value) => value.to_str().ok_or(())?.parse::<u64>().map_err(|_| ())?,
        };
        if !(5..=3600).contains(&seconds) {
            return Err(());
        }
        let mut roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        if let Some(path) = std::env::var_os("APPMON_HEARTBEAT_CA_DER_FILE") {
            roots
                .add(CertificateDer::from(read_config_file(
                    Path::new(&path),
                    16384,
                )?))
                .map_err(|_| ())?;
        }
        let tls =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(|_| ())?
                .with_root_certificates(roots)
                .with_no_client_auth();
        Ok(Some(Self {
            url,
            connector: TlsConnector::from(Arc::new(tls)),
            period: Duration::from_secs(seconds),
        }))
    }

    async fn send(&self) -> Result<(), ()> {
        let host = match self.url.host().ok_or(())? {
            Host::Domain(host) => host.to_owned(),
            Host::Ipv4(host) => host.to_string(),
            Host::Ipv6(host) => host.to_string(),
        };
        let tcp = TcpStream::connect((host.as_str(), self.url.port_or_known_default().ok_or(())?))
            .await
            .map_err(|_| ())?;
        let name = ServerName::try_from(host).map_err(|_| ())?;
        let tls = self.connector.connect(name, tcp).await.map_err(|_| ())?;
        let (mut sender, connection) = http1::Builder::new()
            .max_headers(32)
            .max_buf_size(16384)
            .handshake::<_, Empty<Bytes>>(TokioIo::new(tls))
            .await
            .map_err(|_| ())?;
        let request = Request::post(&self.url[Position::BeforePath..])
            .header("host", &self.url[Position::BeforeHost..Position::AfterPort])
            .header("content-length", "0")
            .header("connection", "close")
            .body(Empty::new())
            .map_err(|_| ())?;
        let _connection = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(connection));
        if sender
            .send_request(request)
            .await
            .map_err(|_| ())?
            .status()
            .is_success()
        {
            Ok(())
        } else {
            Err(())
        }
    }
}

pub async fn run(state: AppState) {
    let heartbeat = match Heartbeat::load() {
        Ok(Some(value)) => value,
        Ok(None) => return,
        Err(()) => {
            tracing::error!(
                code = "HEARTBEAT_CONFIGURATION_INVALID",
                "independent heartbeat disabled"
            );
            return;
        }
    };
    let mut ticker = tokio::time::interval(heartbeat.period);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut previous = None;
    loop {
        tokio::select! {
            biased;
            _ = state.cancel.cancelled() => return,
            _ = ticker.tick() => {}
        }
        let outcome = tokio::select! {
            biased;
            _ = state.cancel.cancelled() => return,
            ready = state.is_ready() => if ready {
                match tokio::select! {
                    biased;
                    _ = state.cancel.cancelled() => return,
                    result = tokio::time::timeout(SEND_TIMEOUT, heartbeat.send()) => result,
                } {
                    Ok(Ok(())) => Outcome::Sent,
                    _ => Outcome::Failed,
                }
            } else {
                Outcome::Unready
            },
        };
        if previous != Some(outcome) {
            match outcome {
                Outcome::Sent => {
                    tracing::info!(event = "heartbeat_sent", "independent heartbeat sent")
                }
                Outcome::Unready => tracing::warn!(
                    event = "heartbeat_unready",
                    "independent heartbeat skipped while AppMon is unready"
                ),
                Outcome::Failed => tracing::warn!(
                    event = "heartbeat_send_failed",
                    "independent heartbeat delivery failed"
                ),
            }
            previous = Some(outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_endpoint_requires_an_explicit_https_ping_path() {
        assert!(ping_url("https://checks.example/ping/fixture").is_ok());
        assert!(ping_url("https://[::1]:8443/fixture\n").is_ok());
        for value in [
            "http://checks.example/fixture",
            "https://checks.example/",
            "https://user@checks.example/fixture",
            "https://checks.example/fixture#fragment",
            "https://checks.example/a\nb",
        ] {
            assert!(ping_url(value).is_err(), "{value}");
        }
    }
}
