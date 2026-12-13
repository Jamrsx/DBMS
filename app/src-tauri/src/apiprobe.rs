//! NexProbe, NexDB's API tester: the request a user builds, `{{variables}}`, auth headers and
//! plain-language errors. Sending lives here too; saved data is in `probestore.rs`.
//! Design: docs/superpowers/specs/2026-12-13-nexdb-0.6.5-design.md

#![allow(dead_code)]

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A request as the NexProbe window builds it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProbeRequest {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub query: Vec<(String, String)>,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Body,
    #[serde(default)]
    pub ignore_cert: bool,
    #[serde(default = "yes")]
    pub follow_redirects: bool,
}

fn yes() -> bool {
    true
}

/// What goes in the request's body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Body {
    #[default]
    None,
    Json { text: String },
    Form { fields: Vec<(String, String)> },
    Raw { text: String, content_type: String },
}

/// Auth helpers (paid). Secrets are kept sealed and referred to by id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Auth {
    #[default]
    None,
    Bearer { secret_id: String },
    Basic { user: String, secret_id: String },
}

/// Replaces every `{{name}}` (spaces inside the braces allowed) with its value. An unknown
/// name stops the send with a message naming it.
pub fn substitute(text: &str, vars: &HashMap<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else { break };
        out.push_str(&rest[..start]);
        let name = rest[start + 2..start + 2 + len].trim();
        match vars.get(name) {
            Some(v) => out.push_str(v),
            None => {
                return Err(format!(
                    "The variable {{{{{name}}}}} has no value. Add it to the environment, or pick another environment."
                ))
            }
        }
        rest = &rest[start + 2 + len + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The request with every variable filled in.
pub fn resolve(req: &ProbeRequest, vars: &HashMap<String, String>) -> Result<ProbeRequest, String> {
    let pairs = |list: &[(String, String)]| -> Result<Vec<(String, String)>, String> {
        list.iter().map(|(k, v)| Ok((substitute(k, vars)?, substitute(v, vars)?))).collect()
    };
    let body = match &req.body {
        Body::None => Body::None,
        Body::Json { text } => Body::Json { text: substitute(text, vars)? },
        Body::Form { fields } => Body::Form { fields: pairs(fields)? },
        Body::Raw { text, content_type } => Body::Raw { text: substitute(text, vars)?, content_type: content_type.clone() },
    };
    Ok(ProbeRequest {
        method: req.method.clone(),
        url: substitute(&req.url, vars)?,
        query: pairs(&req.query)?,
        headers: pairs(&req.headers)?,
        body,
        ignore_cert: req.ignore_cert,
        follow_redirects: req.follow_redirects,
    })
}

/// The `Authorization` header for an auth helper, when its secret is there.
pub fn auth_header(auth: &Auth, secret: Option<&str>) -> Option<(String, String)> {
    let secret = secret?;
    let value = match auth {
        Auth::None => return None,
        Auth::Bearer { .. } => format!("Bearer {secret}"),
        Auth::Basic { user, .. } => {
            format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{secret}")))
        }
    };
    Some(("Authorization".into(), value))
}

/// Why a request failed, for a plain message.
#[derive(Debug, Clone, PartialEq)]
pub enum ErrorKind {
    Connect,
    Timeout,
    Dns,
    Certificate,
    Other(String),
}

/// A failed request in plain words.
pub fn plain_error(kind: &ErrorKind, host: &str) -> String {
    match kind {
        ErrorKind::Connect => format!(
            "Couldn't connect: nothing is answering at {host}. Is its server running? For a NexDB project, start Apache on the Dashboard."
        ),
        ErrorKind::Timeout => format!("{host} took longer than 30 seconds to answer, so NexProbe stopped waiting."),
        ErrorKind::Dns => format!("Couldn't find {host}. Check the address for typos."),
        ErrorKind::Certificate => format!(
            "{host}'s HTTPS certificate isn't trusted. If you trust this site, turn on \"Ignore certificate errors\" for this request."
        ),
        ErrorKind::Other(detail) => format!("The request to {host} failed: {detail}"),
    }
}

/// Bodies bigger than this are saved to a file instead of shown.
pub const SHOW_LIMIT: usize = 5 * 1024 * 1024;

/// A body the window can show as text, or why not.
pub fn show_as_text(bytes: &[u8], limit: usize) -> Result<String, &'static str> {
    if bytes.len() > limit {
        return Err("too large");
    }
    match std::str::from_utf8(bytes) {
        Ok(t) if !t.contains('\0') => Ok(t.to_string()),
        _ => Err("not text"),
    }
}

/// What came back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResponse {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    /// The body as text, when it can be shown.
    pub body: Option<String>,
    /// Where the body was saved when it is too large or not text.
    pub body_file: Option<String>,
    pub size: u64,
    pub elapsed_ms: u64,
    /// Why the body isn't shown, in plain words.
    pub note: Option<String>,
}

fn host_of(url: &str) -> String {
    reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| url.to_string())
}

fn kind_of(e: &reqwest::Error) -> ErrorKind {
    let mut chain = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(s) = src {
        chain.push_str(": ");
        chain.push_str(&s.to_string());
        src = s.source();
    }
    let low = chain.to_lowercase();
    if e.is_timeout() {
        ErrorKind::Timeout
    } else if low.contains("certificate") || low.contains("tls") || low.contains("ssl") {
        ErrorKind::Certificate
    } else if low.contains("dns") || low.contains("lookup") || low.contains("no such host") || low.contains("name or service") {
        ErrorKind::Dns
    } else if e.is_connect() {
        ErrorKind::Connect
    } else {
        ErrorKind::Other(chain)
    }
}

fn urlencoded(pairs: &[(String, String)]) -> String {
    let mut u = reqwest::Url::parse("http://x/").expect("static URL");
    u.query_pairs_mut().extend_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    u.query().unwrap_or("").to_string()
}

/// Sends one request (already resolved). `extra_header` is the auth helper's header; `ca_pem`
/// is NexDB's own certificate authority, trusted for `.test` sites.
pub async fn send(req: &ProbeRequest, extra_header: Option<(String, String)>, ca_pem: Option<&[u8]>) -> Result<ProbeResponse, String> {
    let host = host_of(&req.url);
    let mut url = reqwest::Url::parse(req.url.trim())
        .map_err(|_| "That address isn't complete. Start it with http:// or https://, for example http://hms.test/api.".to_string())?;
    if !req.query.is_empty() {
        url.query_pairs_mut().extend_pairs(req.query.iter().filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k.as_str(), v.as_str())));
    }
    let mut builder = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(if req.follow_redirects { reqwest::redirect::Policy::limited(10) } else { reqwest::redirect::Policy::none() });
    if let Some(pem) = ca_pem {
        if let Ok(cert) = reqwest::Certificate::from_pem(pem) {
            builder = builder.add_root_certificate(cert);
        }
    }
    if req.ignore_cert {
        builder = builder.danger_accept_invalid_certs(true);
    }
    let client = builder.build().map_err(|e| plain_error(&ErrorKind::Other(e.to_string()), &host))?;
    let method = reqwest::Method::from_bytes(req.method.trim().to_uppercase().as_bytes())
        .map_err(|_| format!("\"{}\" isn't a request method NexProbe knows.", req.method))?;
    let mut rb = client.request(method, url);
    for (k, v) in req.headers.iter().filter(|(k, _)| !k.trim().is_empty()) {
        rb = rb.header(k.trim(), v);
    }
    let has = |name: &str| req.headers.iter().any(|(k, _)| k.trim().eq_ignore_ascii_case(name));
    rb = match &req.body {
        Body::None => rb,
        Body::Json { text } => {
            let rb = if has("content-type") { rb } else { rb.header("Content-Type", "application/json") };
            rb.body(text.clone())
        }
        Body::Form { fields } => {
            let rb = if has("content-type") { rb } else { rb.header("Content-Type", "application/x-www-form-urlencoded") };
            rb.body(urlencoded(fields))
        }
        Body::Raw { text, content_type } => {
            let rb = if has("content-type") || content_type.is_empty() { rb } else { rb.header("Content-Type", content_type.as_str()) };
            rb.body(text.clone())
        }
    };
    if let Some((k, v)) = extra_header {
        rb = rb.header(k, v);
    }
    let started = std::time::Instant::now();
    let resp = rb.send().await.map_err(|e| plain_error(&kind_of(&e), &host))?;
    let status = resp.status();
    let headers = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
        .collect();
    let bytes = resp.bytes().await.map_err(|e| plain_error(&kind_of(&e), &host))?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let (body, body_file, note) = match show_as_text(&bytes, SHOW_LIMIT) {
        Ok(t) => (Some(t), None, None),
        Err(why) => {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!("nexprobe-{}-{n}.bin", std::process::id()));
            std::fs::write(&path, &bytes).map_err(|e| format!("Couldn't keep the response: {e}"))?;
            let note = if why == "too large" {
                "The response is too large to show here. Save it to a file to open it."
            } else {
                "The response isn't text (an image or a file, for example). Save it to a file to open it."
            };
            (None, Some(path.display().to_string()), Some(note.to_string()))
        }
    };
    Ok(ProbeResponse {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("").to_string(),
        headers,
        body,
        body_file,
        size: bytes.len() as u64,
        elapsed_ms,
        note,
    })
}

/// Requests in flight, by the window's run id, so Cancel can stop one.
#[derive(Default)]
pub struct ProbeRuns(std::sync::Mutex<HashMap<u32, tokio::sync::oneshot::Sender<()>>>);

impl ProbeRuns {
    /// Runs `fut` until it ends or `cancel(run_id)` is called.
    pub async fn run<F>(&self, run_id: u32, fut: F) -> Result<ProbeResponse, String>
    where
        F: std::future::Future<Output = Result<ProbeResponse, String>>,
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(run_id, tx);
        let out = tokio::select! {
            r = fut => r,
            _ = rx => Err("Cancelled. Nothing more was received.".to_string()),
        };
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&run_id);
        out
    }

    pub fn cancel(&self, run_id: u32) {
        if let Some(tx) = self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&run_id) {
            let _ = tx.send(());
        }
    }
}

/// NexDB's certificate authority, when it has one.
pub fn nexdb_ca() -> Option<Vec<u8>> {
    let ca = crate::admin::ensure_ca_existing(&crate::admin::ca_dir()).ok()?;
    std::fs::read(ca.cert_path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn substitute_fills_known_variables() {
        let v = vars(&[("base_url", "http://hms.test"), ("token", "abc")]);
        assert_eq!(substitute("{{base_url}}/api/users", &v).unwrap(), "http://hms.test/api/users");
        assert_eq!(substitute("Bearer {{ token }}", &v).unwrap(), "Bearer abc");
        assert_eq!(substitute("no vars", &v).unwrap(), "no vars");
    }

    #[test]
    fn substitute_names_the_unknown_variable() {
        let err = substitute("{{nope}}/x", &HashMap::new()).unwrap_err();
        assert!(err.contains("nope"), "{err}");
    }

    #[test]
    fn resolve_replaces_in_url_query_headers_and_body() {
        let v = vars(&[("h", "hms.test"), ("id", "7"), ("t", "xyz"), ("n", "Ann")]);
        let req = ProbeRequest {
            method: "POST".into(),
            url: "http://{{h}}/users".into(),
            query: vec![("id".into(), "{{id}}".into())],
            headers: vec![("X-Token".into(), "{{t}}".into())],
            body: Body::Json { text: r#"{"name":"{{n}}"}"#.into() },
            ignore_cert: false,
            follow_redirects: true,
        };
        let r = resolve(&req, &v).unwrap();
        assert_eq!(r.url, "http://hms.test/users");
        assert_eq!(r.query[0].1, "7");
        assert_eq!(r.headers[0].1, "xyz");
        assert!(matches!(r.body, Body::Json { ref text } if text == r#"{"name":"Ann"}"#));
    }

    #[test]
    fn bearer_and_basic_build_authorization() {
        let bearer = Auth::Bearer { secret_id: "s".into() };
        assert_eq!(auth_header(&bearer, Some("abc")), Some(("Authorization".into(), "Bearer abc".into())));
        let basic = Auth::Basic { user: "u".into(), secret_id: "s".into() };
        assert_eq!(auth_header(&basic, Some("p")), Some(("Authorization".into(), "Basic dTpw".into())));
        assert_eq!(auth_header(&bearer, None), None);
        assert_eq!(auth_header(&Auth::None, Some("x")), None);
    }

    #[test]
    fn connect_error_says_what_to_check() {
        let msg = plain_error(&ErrorKind::Connect, "hms.test");
        assert!(msg.contains("hms.test") && msg.contains("running"), "{msg}");
    }

    #[test]
    fn big_or_binary_bodies_are_not_shown() {
        assert_eq!(show_as_text(&vec![b'a'; 6 * 1024 * 1024], SHOW_LIMIT), Err("too large"));
        assert_eq!(show_as_text(&[0xff, 0xfe, 0x00], SHOW_LIMIT), Err("not text"));
        assert_eq!(show_as_text(br#"{"ok":true}"#, SHOW_LIMIT), Ok(r#"{"ok":true}"#.to_string()));
    }

    fn plain(url: String) -> ProbeRequest {
        ProbeRequest { method: "GET".into(), url, query: vec![], headers: vec![], body: Body::None, ignore_cert: false, follow_redirects: true }
    }

    #[tokio::test]
    async fn send_reads_status_headers_body_and_time() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            s.write_all(b"HTTP/1.1 201 Created\r\nX-Probe: yes\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi").unwrap();
        });
        let r = send(&plain(format!("http://127.0.0.1:{port}/x")), None, None).await.unwrap();
        assert_eq!(r.status, 201);
        assert!(r.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-probe") && v == "yes"));
        assert_eq!(r.body.as_deref(), Some("hi"));
        assert_eq!(r.size, 2);
    }

    #[tokio::test]
    async fn nothing_listening_gives_a_plain_message() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let err = send(&plain(format!("http://127.0.0.1:{port}/")), None, None).await.unwrap_err();
        assert!(err.contains("running"), "{err}");
    }
}
