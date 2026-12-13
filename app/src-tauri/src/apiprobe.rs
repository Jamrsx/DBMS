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
}
