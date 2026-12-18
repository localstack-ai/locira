use anyhow::{Context, Result};
use axum::extract::ConnectInfo;
use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as HyperAutoBuilder;
use hyper_util::service::TowerToHyperService;
use rcgen::{CertificateParams, DnType, KeyPair, SanType};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sha2::{Digest, Sha256};
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tower::{Service, ServiceExt};

pub struct TlsArtifacts {
    pub cert_pem: String,
    pub key_pem: String,
    pub fingerprint_sha256: String,
    pub server_config: Arc<rustls::ServerConfig>,
}

pub fn ensure_self_signed_tls(locira_home: &Path, lan_ips: &[IpAddr]) -> Result<TlsArtifacts> {
    let tls_dir = locira_home.join("tls");
    std::fs::create_dir_all(&tls_dir)?;
    let cert_path = tls_dir.join("cert.pem");
    let key_path = tls_dir.join("key.pem");
    let ips_path = tls_dir.join("ips.txt");

    let mut ip_list: Vec<String> = lan_ips.iter().map(|ip| ip.to_string()).collect();
    ip_list.sort();
    ip_list.dedup();
    let ips_stamp = ip_list.join(",");

    let need_regen = !cert_path.exists()
        || !key_path.exists()
        || std::fs::read_to_string(&ips_path).ok().as_deref() != Some(&ips_stamp);

    let (cert_pem, key_pem) = if need_regen {
        let mut sans = vec![
            SanType::DnsName("localhost".try_into()?),
            SanType::IpAddress(IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)),
            SanType::IpAddress(IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)),
        ];
        for ip in lan_ips {
            sans.push(SanType::IpAddress(*ip));
        }

        let mut params = CertificateParams::default();
        params.subject_alt_names = sans;
        params
            .distinguished_name
            .push(DnType::CommonName, "Locira Local WebXR");

        let key_pair = KeyPair::generate()?;
        let cert = params.self_signed(&key_pair)?;
        let cert_pem = cert.pem();
        let key_pem = key_pair.serialize_pem();

        std::fs::write(&cert_path, &cert_pem)?;
        let key_tmp = key_path.with_extension("pem.tmp");
        std::fs::write(&key_tmp, &key_pem)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&key_tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&key_tmp, &key_path)?;
        std::fs::write(&ips_path, &ips_stamp)?;
        (cert_pem, key_pem)
    } else {
        (
            std::fs::read_to_string(&cert_path)?,
            std::fs::read_to_string(&key_path)?,
        )
    };

    let certs = parse_certs_pem(&cert_pem)?;
    let key = parse_private_key_pem(&key_pem)?;

    let fingerprint_sha256 = certs
        .first()
        .map(|c| {
            let mut h = Sha256::new();
            h.update(c.as_ref());
            hex::encode(h.finalize())
        })
        .unwrap_or_default();

    #[allow(deprecated)]
    let mut cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .context("failed to build rustls ServerConfig")?;
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    Ok(TlsArtifacts {
        cert_pem,
        key_pem,
        fingerprint_sha256,
        server_config: Arc::new(cfg),
    })
}

fn parse_certs_pem(pem: &str) -> Result<Vec<CertificateDer<'static>>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    let mut in_block = false;
    for line in pem.lines() {
        let t = line.trim();
        if t == "-----BEGIN CERTIFICATE-----" {
            in_block = true;
            cur.clear();
        } else if t == "-----END CERTIFICATE-----" {
            in_block = false;
            let raw = base64_decode(&cur.join(""))?;
            out.push(CertificateDer::from(raw));
        } else if in_block {
            cur.push(t.to_string());
        }
    }
    anyhow::ensure!(!out.is_empty(), "no certificates found in cert.pem");
    Ok(out)
}

fn parse_private_key_pem(pem: &str) -> Result<PrivateKeyDer<'static>> {
    let mut cur = Vec::new();
    let mut in_block = false;
    let mut kind = "";
    for line in pem.lines() {
        let t = line.trim();
        if t.starts_with("-----BEGIN ") && t.ends_with("KEY-----") {
            in_block = true;
            kind = if t.contains("RSA PRIVATE") {
                "pkcs1"
            } else if t.contains("EC PRIVATE") {
                "sec1"
            } else {
                "pkcs8"
            };
            cur.clear();
        } else if t.starts_with("-----END ") && t.ends_with("KEY-----") {
            let raw = base64_decode(&cur.join(""))?;
            return Ok(match kind {
                "pkcs1" => PrivateKeyDer::Pkcs1(raw.into()),
                "sec1" => PrivateKeyDer::Sec1(raw.into()),
                _ => PrivateKeyDer::Pkcs8(raw.into()),
            });
        } else if in_block {
            cur.push(t.to_string());
        }
    }
    anyhow::bail!("no private key found in key.pem")
}

fn base64_decode(input: &str) -> Result<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0]).context("invalid base64")?;
        let b = val(chunk[1]).context("invalid base64")?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() >= 3 && chunk[2] != b'=' {
            let c = val(chunk[2]).context("invalid base64")?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() == 4 && chunk[3] != b'=' {
                let d = val(chunk[3]).context("invalid base64")?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

pub async fn serve_tls_listener(
    listener: TcpListener,
    tls_cfg: Arc<rustls::ServerConfig>,
    router: Router,
) -> Result<()> {
    let acceptor = TlsAcceptor::from(tls_cfg);
    loop {
        let (stream, peer_addr) = match listener.accept().await {
            Ok(pair) => pair,
            Err(e) => {
                tracing::warn!("TLS accept error: {e}");
                continue;
            }
        };
        let acceptor = acceptor.clone();
        let app = router.clone();
        tokio::spawn(async move {
            let Ok(tls_stream) = acceptor.accept(stream).await else {
                return;
            };
            let io = TokioIo::new(tls_stream);
            let svc = tower::service_fn(move |mut req: hyper::Request<hyper::body::Incoming>| {
                let mut app = app.clone();
                async move {
                    req.extensions_mut().insert(ConnectInfo(peer_addr));
                    ServiceExt::<hyper::Request<hyper::body::Incoming>>::ready(&mut app)
                        .await
                        .unwrap()
                        .call(req)
                        .await
                }
            });
            let hyper_svc = TowerToHyperService::new(svc);
            let _ = HyperAutoBuilder::new(TokioExecutor::new())
                .serve_connection_with_upgrades(io, hyper_svc)
                .await;
        });
    }
}
