//! A stand-in for the agent's gateway (M7, task 9a; design m7-shared-services.md, "Task 9a in detail"). The sandbox
//! reaches it as an https proxy: it answers `CONNECT`, ends TLS with a certificate for the ledger's name that its own
//! certificate authority signed (the sandbox's machine trusts that authority, through `SSL_CERT_FILE`), takes the
//! `Authorization` the sandbox sent, puts the agent's credential in its place, and sends the request on to the
//! service. It writes down what it was sent, so a test can show that the stand-in never went further.
//!
//! The certificates are made by each run and never kept.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Gateway {
    /// The proxy's address, for `HTTPS_PROXY`.
    pub proxy: String,
    /// The certificate authority's file, for `SSL_CERT_FILE`.
    pub authority: String,
    /// Each request's `Authorization` as the sandbox sent it (`None`: it sent none).
    pub sent: Arc<Mutex<Vec<Option<String>>>>,
    folder: std::path::PathBuf,
}

impl Gateway {
    /// A gateway for the ledger's `name`, in front of the service at `service`, putting `keys[stand_in]` in place of
    /// each stand-in it knows. A request with no stand-in it knows is sent on with no `Authorization`.
    pub fn start(name: &str, service: SocketAddr, keys: HashMap<String, String>) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "ledger-gateway-{}-{}",
            std::process::id(),
            service.port()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let authority_key = rcgen::KeyPair::generate().unwrap();
        let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "stand-in gateway authority");
        let authority = params.self_signed(&authority_key).unwrap();
        let authority_file = folder.join("authority.pem");
        std::fs::write(&authority_file, authority.pem()).unwrap();
        let key = rcgen::KeyPair::generate().unwrap();
        let certificate = rcgen::CertificateParams::new(vec![name.to_string()])
            .unwrap()
            .signed_by(&key, &authority, &authority_key)
            .unwrap();
        let private = rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der());
        let config = Arc::new(
            rustls::ServerConfig::builder_with_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.der().clone()], private.into())
            .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let sent = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&sent);
        let keys = Arc::new(keys);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (config, record, keys) =
                    (Arc::clone(&config), Arc::clone(&record), Arc::clone(&keys));
                std::thread::spawn(move || tunnel(stream, config, service, &record, &keys));
            }
        });
        Self {
            proxy,
            authority: authority_file.display().to_string(),
            sent,
            folder,
        }
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.folder).ok();
    }
}

/// One tunnel: the `CONNECT`, TLS, then one request at a time, each sent on to the service in a connection of its own.
fn tunnel(
    stream: TcpStream,
    config: Arc<rustls::ServerConfig>,
    service: SocketAddr,
    record: &Mutex<Vec<Option<String>>>,
    keys: &HashMap<String, String>,
) {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || !line.starts_with("CONNECT ") {
        return;
    }
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim_end().is_empty() {
            break;
        }
    }
    let mut stream = stream;
    if stream
        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
        .is_err()
    {
        return;
    }
    let connection = rustls::ServerConnection::new(config).unwrap();
    let mut tls = rustls::StreamOwned::new(connection, stream);
    // the request's head, inside TLS
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match tls.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default().to_string();
    let mut headers = Vec::new();
    let mut authorization = None;
    let mut length = 0usize;
    for header in lines.filter(|header| !header.is_empty()) {
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let lower = name.trim().to_ascii_lowercase();
        match lower.as_str() {
            "authorization" => authorization = Some(value.trim().to_string()),
            "connection" => {}
            "content-length" => {
                length = value.trim().parse().unwrap_or(0);
                headers.push(header.to_string());
            }
            _ => headers.push(header.to_string()),
        }
    }
    let mut body = vec![0; length];
    if tls.read_exact(&mut body).is_err() {
        return;
    }
    record.lock().unwrap().push(authorization.clone());
    let stand_in = authorization
        .as_deref()
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    if let Some(key) = keys.get(stand_in) {
        headers.push(format!("Authorization: Bearer {key}"));
    }
    headers.push("Connection: close".to_string());
    let mut forwarded = format!("{request_line}\r\n{}\r\n\r\n", headers.join("\r\n")).into_bytes();
    forwarded.extend(body);
    let Ok(mut to_service) = TcpStream::connect(service) else {
        return;
    };
    if to_service.write_all(&forwarded).is_err() {
        return;
    }
    let mut answer = Vec::new();
    to_service.read_to_end(&mut answer).ok();
    // one request a tunnel: the sandbox is told so, and opens another for the next
    let text = String::from_utf8_lossy(&answer);
    if !text
        .split("\r\n\r\n")
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .contains("\r\nconnection: close")
        && let Some(end) = answer.windows(2).position(|pair| pair == b"\r\n")
    {
        answer.splice(end + 2..end + 2, b"Connection: close\r\n".iter().copied());
    }
    tls.write_all(&answer).ok();
    tls.conn.send_close_notify();
    tls.flush().ok();
}
