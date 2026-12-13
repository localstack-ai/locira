use crate::traits::TelemetrySink;
use crate::types::TelemetryEvent;
use async_trait::async_trait;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Lightweight non-blocking HTTP telemetry forwarder for stdio MCP / CLI -> running `locira ui`.
pub struct HttpTelemetrySink {
    host_port: String,
    path: String,
}

impl HttpTelemetrySink {
    pub fn from_url(url: &str) -> Self {
        let trimmed = url.trim();
        let stripped = trimmed
            .strip_prefix("http://")
            .or_else(|| trimmed.strip_prefix("https://"))
            .unwrap_or(trimmed);
        let (raw_host_port, raw_path) = match stripped.find('/') {
            Some(idx) => (&stripped[..idx], &stripped[idx..]),
            None => (stripped, "/v1/telemetry/event"),
        };
        let host_clean = raw_host_port.trim();
        let has_port = if host_clean.starts_with('[') {
            host_clean.contains("]:")
        } else {
            host_clean.contains(':')
        };
        let host_port = if has_port || host_clean.is_empty() {
            host_clean.to_string()
        } else {
            format!("{host_clean}:8777")
        };
        let path = if raw_path.trim().is_empty() || raw_path.trim() == "/" {
            "/v1/telemetry/event".to_string()
        } else {
            raw_path.to_string()
        };
        Self { host_port, path }
    }
}

#[async_trait]
impl TelemetrySink for HttpTelemetrySink {
    async fn emit(&self, event: TelemetryEvent) {
        let Ok(body) = serde_json::to_string(&event) else {
            return;
        };
        let addr = self.host_port.clone();
        let path = self.path.clone();

        // Complete HTTP request/response handshake briefly so Axum finishes handling before close.
        let _ = tokio::time::timeout(Duration::from_millis(250), async move {
            if let Ok(mut stream) = TcpStream::connect(&addr).await {
                let req = format!(
                    "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                if stream.write_all(req.as_bytes()).await.is_ok() {
                    let _ = stream.flush().await;
                    let _ = stream.shutdown().await;
                    let mut resp = [0u8; 64];
                    let _ = stream.read(&mut resp).await;
                }
            }
        })
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_url_normalizes_bare_ip_and_full_urls() {
        let s1 = HttpTelemetrySink::from_url("192.168.1.50");
        assert_eq!(s1.host_port, "192.168.1.50:8777");
        assert_eq!(s1.path, "/v1/telemetry/event");

        let s2 = HttpTelemetrySink::from_url("127.0.0.1:8790");
        assert_eq!(s2.host_port, "127.0.0.1:8790");
        assert_eq!(s2.path, "/v1/telemetry/event");

        let s3 = HttpTelemetrySink::from_url("http://127.0.0.1");
        assert_eq!(s3.host_port, "127.0.0.1:8777");
        assert_eq!(s3.path, "/v1/telemetry/event");

        let s4 = HttpTelemetrySink::from_url("http://127.0.0.1:8781/v1/telemetry/event");
        assert_eq!(s4.host_port, "127.0.0.1:8781");
        assert_eq!(s4.path, "/v1/telemetry/event");
    }
}
