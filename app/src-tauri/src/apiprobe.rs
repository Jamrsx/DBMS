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
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Body {
    #[default]
    None,
    Json { text: String },
    Form { fields: Vec<(String, String)> },
    Raw { text: String, content_type: String },
}

/// Auth helpers (paid). Secrets are kept sealed and referred to by id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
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

fn kind_of(e: reqwest::Error) -> ErrorKind {
    // The address is left out of the text: "/api/certificates" says nothing about HTTPS.
    let https = e.url().is_none_or(|u| u.scheme() == "https");
    let e = e.without_url();
    let mut chain = e.to_string();
    let mut src = std::error::Error::source(&e);
    while let Some(s) = src {
        chain.push_str(": ");
        chain.push_str(&s.to_string());
        src = s.source();
    }
    let low = chain.to_lowercase();
    if e.is_timeout() {
        ErrorKind::Timeout
    } else if https && (low.contains("certificate") || low.contains("tls") || low.contains("ssl")) {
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
    // "localhost:8000/api" parses as an address of the kind "localhost:", so check that too.
    let mut url = reqwest::Url::parse(req.url.trim())
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .ok_or("That address isn't complete. Start it with http:// or https://, for example http://hms.test/api.")?;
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
    let resp = rb.send().await.map_err(|e| plain_error(&kind_of(e), &host))?;
    let status = resp.status();
    let headers = resp
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
        .collect();
    let bytes = resp.bytes().await.map_err(|e| plain_error(&kind_of(e), &host))?;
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

/// Requests in flight, by window and the window's own run id, so Cancel can stop one.
#[derive(Default)]
pub struct ProbeRuns(std::sync::Mutex<HashMap<(String, u32), tokio::sync::oneshot::Sender<()>>>);

impl ProbeRuns {
    /// Runs `fut` until it ends or `cancel(window, run_id)` is called.
    pub async fn run<F>(&self, window: &str, run_id: u32, fut: F) -> Result<ProbeResponse, String>
    where
        F: std::future::Future<Output = Result<ProbeResponse, String>>,
    {
        let key = (window.to_string(), run_id);
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone(), tx);
        let out = tokio::select! {
            r = fut => r,
            Ok(()) = rx => Err("Cancelled. Nothing more was received.".to_string()),
        };
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        out
    }

    pub fn cancel(&self, window: &str, run_id: u32) {
        if let Some(tx) = self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&(window.to_string(), run_id)) {
            let _ = tx.send(());
        }
    }
}

/// NexDB's certificate authority, when it has one.
pub fn nexdb_ca() -> Option<Vec<u8>> {
    let ca = crate::admin::ensure_ca_existing(&crate::admin::ca_dir()).ok()?;
    std::fs::read(ca.cert_path).ok()
}

/// A Laravel route, for the route list.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub methods: Vec<String>,
    pub uri: String,
    pub name: Option<String>,
    pub is_api: bool,
}

/// The route list, or why it couldn't be read (with artisan's own output behind "Show details").
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RouteList {
    pub routes: Vec<Route>,
    pub error: Option<String>,
    pub details: Option<String>,
}

#[derive(Deserialize)]
struct RawRoute {
    method: String,
    uri: String,
    #[serde(default)]
    name: Option<String>,
}

/// Reads `php artisan route:list --json`: HEAD dropped, API routes first, then by address.
pub fn parse_routes(json: &str) -> Result<Vec<Route>, String> {
    // Warnings PHP prints before the JSON are skipped.
    let start = json.find('[').ok_or("Laravel's route list came back in a form NexProbe can't read.")?;
    let raw: Vec<RawRoute> =
        serde_json::from_str(&json[start..]).map_err(|_| "Laravel's route list came back in a form NexProbe can't read.".to_string())?;
    let mut routes: Vec<Route> = raw
        .into_iter()
        .map(|r| {
            let uri = r.uri;
            Route {
                methods: r.method.split('|').filter(|m| *m != "HEAD" && !m.is_empty()).map(str::to_string).collect(),
                is_api: uri.trim_start_matches('/').starts_with("api/") || uri == "api",
                uri,
                name: r.name,
            }
        })
        .filter(|r| !r.methods.is_empty())
        .collect();
    routes.sort_by(|a, b| b.is_api.cmp(&a.is_api).then_with(|| a.uri.cmp(&b.uri)));
    Ok(routes)
}

/// Runs the route list for a Laravel project, stopping after 30 seconds.
pub fn route_list(mut cmd: std::process::Command) -> RouteList {
    use std::io::Read;
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return RouteList { error: Some(format!("Couldn't run PHP: {e}")), ..Default::default() },
    };
    let mut out = child.stdout.take().expect("piped");
    let mut err = child.stderr.take().expect("piped");
    let out_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let err_t = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if started.elapsed() < std::time::Duration::from_secs(30) => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let stdout = out_t.join().unwrap_or_default();
    let stderr = err_t.join().unwrap_or_default();
    let details = format!("{stdout}{stderr}").trim().to_string();
    let Some(status) = status else {
        return RouteList { error: Some("Laravel took longer than 30 seconds to list its routes, so NexProbe stopped it.".into()), details: Some(details), ..Default::default() };
    };
    if status.success() {
        if let Ok(routes) = parse_routes(&stdout) {
            return RouteList { routes, ..Default::default() };
        }
    }
    let first = details.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
    RouteList {
        error: Some(if first.is_empty() {
            "Laravel couldn't list its routes.".to_string()
        } else {
            format!("Laravel couldn't list its routes: {first}")
        }),
        details: Some(details),
        ..Default::default()
    }
}

/// A project name safe to put in the window's address, or None.
pub fn window_project(project: Option<String>) -> Option<String> {
    project.filter(|p| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
}

/// The NexProbe window's title.
pub fn probe_title(project: Option<&str>) -> String {
    match project {
        Some(p) => format!("{p} · NexProbe"),
        None => "NexProbe".into(),
    }
}

/// Whether `path` is a response NexProbe kept in the temp folder (the only files it may copy).
pub fn is_probe_temp(path: &std::path::Path, temp: &std::path::Path) -> bool {
    path.parent() == Some(temp) && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("nexprobe-"))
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

    #[test]
    fn routes_api_first_without_head() {
        let json = r#"[{"domain":null,"method":"GET|HEAD","uri":"/","name":null,"action":"Closure","middleware":["web"]},
                       {"domain":null,"method":"POST","uri":"api/login","name":"login","action":"x","middleware":["api"]}]"#;
        let routes = parse_routes(json).unwrap();
        assert_eq!(routes.len(), 2);
        assert_eq!((routes[0].methods.clone(), routes[0].uri.as_str(), routes[0].is_api), (vec!["POST".to_string()], "api/login", true));
        assert_eq!((routes[1].methods.clone(), routes[1].uri.as_str()), (vec!["GET".to_string()], "/"));
        assert_eq!(routes[0].name.as_deref(), Some("login"));
    }

    #[test]
    fn garbled_route_output_says_so() {
        let err = parse_routes("Warning: something\n not json").unwrap_err();
        assert!(err.contains("route list"), "{err}");
    }

    #[test]
    fn probe_window_title_names_the_project() {
        assert_eq!(probe_title(Some("hms")), "hms · NexProbe");
        assert_eq!(probe_title(None), "NexProbe");
        assert_eq!(window_project(Some("../evil".into())), None);
        assert_eq!(window_project(Some("my-shop".into())).as_deref(), Some("my-shop"));
    }

    #[test]
    fn only_nexprobe_temp_files_can_be_saved() {
        let temp = std::env::temp_dir();
        assert!(is_probe_temp(&temp.join("nexprobe-1-2.bin"), &temp));
        assert!(!is_probe_temp(&temp.join("other.bin"), &temp));
        assert!(!is_probe_temp(std::path::Path::new("/etc/nexprobe-1.bin"), &temp));
    }

    #[test]
    fn window_json_uses_camel_case_fields() {
        let a: Auth = serde_json::from_str(r#"{"kind":"basic","user":"u","secretId":"s1"}"#).unwrap();
        assert_eq!(a, Auth::Basic { user: "u".into(), secret_id: "s1".into() });
        let b: Body = serde_json::from_str(r#"{"kind":"raw","text":"x","contentType":"text/plain"}"#).unwrap();
        assert_eq!(b, Body::Raw { text: "x".into(), content_type: "text/plain".into() });
        let r: ProbeRequest = serde_json::from_str(r#"{"method":"GET","url":"u","ignoreCert":true}"#).unwrap();
        assert!(r.ignore_cert && r.follow_redirects);
    }

    #[tokio::test]
    async fn an_http_address_never_gets_certificate_advice() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let err = send(&plain(format!("http://127.0.0.1:{port}/api/ssl-certificates")), None, None).await.unwrap_err();
        assert!(err.contains("running") && !err.contains("certificate"), "{err}");
    }

    #[tokio::test]
    async fn an_address_without_http_says_how_to_start_it() {
        let err = send(&plain("localhost:8000/api".into()), None, None).await.unwrap_err();
        assert!(err.contains("http://"), "{err}");
    }

    #[tokio::test]
    async fn two_windows_with_the_same_run_number_dont_stop_each_other() {
        let runs = ProbeRuns::default();
        let done = |ms: u64| async move {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            Err::<ProbeResponse, String>("finished".into())
        };
        let (a, b, _) = tokio::join!(runs.run("probe-1", 1, done(150)), runs.run("probe-2", 1, done(150)), async {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            runs.cancel("probe-2", 1);
        });
        assert_eq!(a.unwrap_err(), "finished");
        assert!(b.unwrap_err().contains("Cancelled"));
    }
}
