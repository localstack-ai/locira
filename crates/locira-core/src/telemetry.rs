use crate::traits::TelemetrySink;
use crate::types::TelemetryEvent;
use async_trait::async_trait;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

/// Lightweight non-blocking HTTP telemetry forwarder for stdio MCP / CLI -> running `locira ui`.
pub struct HttpTelemetrySink {
    host_port: String,
    path: String,
}

impl HttpTelemetrySink {
    pub fn from_url(url: &str) -> Self {
        let stripped = url
            .trim()
            .strip_prefix("http://")
            .unwrap_or_else(|| url.trim());
        let (host_port, path) = match stripped.find('/') {
            Some(idx) => (&stripped[..idx], &stripped[idx..]),
            None => (stripped, "/v1/telemetry/event"),
        };
        Self {
            host_port: host_port.to_string(),
            path: path.to_string(),
        }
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

        // Fire-and-forget with 15ms timeout so recall latency is never impacted when UI is closed.
        let _ = tokio::time::timeout(Duration::from_millis(15), async move {
            if let Ok(mut stream) = TcpStream::connect(&addr).await {
                let req = format!(
                    "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(req.as_bytes()).await;
            }
        })
        .await;
    }
}
