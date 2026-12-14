//! Network diagnostics + error classification (Task 8).

#[cfg(test)]
mod diagnose_tests;

use rustls::{ClientConfig, RootCertStore};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Classify pasted agy output into an error category.
pub fn classify(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if t.contains("not eligible for antigravity") || t.contains("user is ineligible") || t.contains("not currently available in your location") {
        "eligibility-gate"
    } else if t.contains("user location is not supported") {
        "server-400-location"
    } else if t.contains("#3501") || t.contains("valid license") {
        "account-3501"
    } else if t.contains("verification required") || t.contains("verify your account") {
        "account-verification"
    } else if t.contains("quota exceeded") || t.contains("rate limit") {
        "quota"
    } else {
        "unknown"
    }
}

fn tls_config() -> ClientConfig {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth()
}

/// TCP+TLS handshake probe. Returns Ok("tls-ok") when the handshake completes.
pub fn probe(host: &str, port: u16) -> Result<String, String> {
    let addr = format!("{host}:{port}");
    let stream = TcpStream::connect(resolve(host, port)?)
        .map_err(|e| format!("connect {addr}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();

    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| format!("server name: {e}"))?;
    let conn = rustls::ClientConnection::new(std::sync::Arc::new(tls_config()), server_name)
        .map_err(|e| format!("client: {e}"))?;
    let mut tls = rustls::StreamOwned::new(conn, stream);

    // StreamOwned drives the handshake on first read. Any response (even an
    // alert or EOF) after a successful handshake means "reachable".
    let mut buf = [0u8; 4096];
    match tls.read(&mut buf) {
        Ok(_) => Ok("tls-ok".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok("tls-ok (server closed after handshake)".to_string()),
        Err(e) => Err(format!("tls: {e}")),
    }
}

fn resolve(host: &str, port: u16) -> Result<std::net::SocketAddr, String> {
    use std::net::ToSocketAddrs;
    (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("dns {host}: {e}"))?
        .next()
        .ok_or_else(|| format!("dns {host}: no addresses"))
}

/// Exit IP via ipify. With geo=true, also country via ip-api.com.
pub fn exit_ip(geo: bool) -> Result<(String, Option<String>), String> {
    let body = json_body(&http_get("https://api.ipify.org", "/?format=json")?);
    let ip = body
        .get("ip")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("unexpected ipify response: {body}"))?
        .to_string();
    let country = if geo {
        http_get(&format!("https://ip-api.com/json/{ip}"), "?fields=countryCode")
            .ok()
            .and_then(|r| json_body(&r).get("countryCode").and_then(|v| v.as_str()).map(String::from))
    } else {
        None
    };
    Ok((ip, country))
}

/// Extract the JSON body from a raw HTTP response (after the blank line).
fn json_body(resp: &str) -> serde_json::Value {
    let after = resp.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or(resp);
    serde_json::from_str(after.trim()).unwrap_or(serde_json::Value::Null)
}

fn http_get(url: &str, path: &str) -> Result<String, String> {
    // Parse host from url (https or http)
    let (scheme, rest) = url.split_once("://").ok_or_else(|| "bad url".to_string())?;
    let host_port = rest.split('/').next().unwrap_or("");
    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().unwrap_or(if scheme == "https" { 443 } else { 80 })),
        None => (host_port, if scheme == "https" { 443 } else { 80 }),
    };

    if scheme == "https" {
        let stream = TcpStream::connect((host, port)).map_err(|e| format!("connect: {e}"))?;
        stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
        let cfg = tls_config();
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| e.to_string())?;
        let conn = rustls::ClientConnection::new(std::sync::Arc::new(cfg), server_name).map_err(|e| e.to_string())?;
        let mut tls = rustls::StreamOwned::new(conn, stream);
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: agfix\r\nConnection: close\r\n\r\n");
        tls.write_all(req.as_bytes()).map_err(|e| format!("write: {e}"))?;
        let mut resp = String::new();
        tls.read_to_string(&mut resp).map_err(|e| format!("read: {e}"))?;
        Ok(resp)
    } else {
        let mut stream = TcpStream::connect((host, port)).map_err(|e| format!("connect: {e}"))?;
        stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: agfix\r\nConnection: close\r\n\r\n");
        stream.write_all(req.as_bytes()).map_err(|e| format!("write: {e}"))?;
        let mut resp = String::new();
        stream.read_to_string(&mut resp).map_err(|e| format!("read: {e}"))?;
        Ok(resp)
    }
}

/// Full diagnose report.
pub fn run(geo: bool, text: Option<&std::path::Path>) -> String {
    let mut out = String::new();

    // 1. Classify pasted output if provided.
    if let Some(p) = text {
        match std::fs::read_to_string(p) {
            Ok(t) => {
                let c = classify(&t);
                out.push_str(&format!("pasted output category: {c}\n"));
                out.push_str(&explain(c));
            }
            Err(e) => out.push_str(&format!("pasted output: cannot read {p:?}: {e}\n")),
        }
    }

    // 2. Endpoint reachability through current routing.
    for host in ["cloudcode-pa.googleapis.com", "daily-cloudcode-pa.googleapis.com"] {
        match probe(host, 443) {
            Ok(_) => out.push_str(&format!("{host}: reachable\n")),
            Err(e) => out.push_str(&format!("{host}: UNREACHABLE ({e})\n")),
        }
    }

    // 3. Exit IP.
    match exit_ip(geo) {
        Ok((ip, country)) => {
            out.push_str(&format!("exit ip: {ip}"));
            if let Some(c) = country {
                out.push_str(&format!(" (country: {c})"));
            }
            out.push('\n');
        }
        Err(e) => out.push_str(&format!("exit ip: lookup failed ({e})\n")),
    }

    out
}

fn explain(category: &str) -> String {
    match category {
        "eligibility-gate" => "client-side gate → `agfix patch` should fix this\n".to_string(),
        "server-400-location" => "server-side per-request gate (inside TLS) → NOT patchable; switch v2rayN exit server or account region\n".to_string(),
        "account-3501" => "account-side (license/#3501) → NOT fixable by patch or network\n".to_string(),
        "account-verification" => "account-side (verification) → NOT fixable by patch or network\n".to_string(),
        "quota" => "quota/rate-limit → wait or different account/project\n".to_string(),
        _ => "unknown category — check agy output manually\n".to_string(),
    }
}
