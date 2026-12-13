//! NexProbe's saved data (paid): history, collections, environments and sealed secrets, in
//! NexDB's own app data, never in a project folder.
//! Design: docs/superpowers/specs/2026-12-13-nexdb-0.6.5-design.md

use crate::apiprobe::{Auth, ProbeRequest};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// How many sent requests history keeps.
pub const HISTORY_MAX: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub at: String,
    pub request: ProbeRequest,
    pub status: Option<u16>,
    pub elapsed_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedRequest {
    pub id: String,
    pub name: String,
    pub request: ProbeRequest,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub env: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<SavedRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub id: String,
    pub name: String,
    /// A NexDB project; its address becomes `{{base_url}}` unless the user set one.
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub vars: Vec<(String, String)>,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// NexProbe's folder in NexDB's app data.
    pub fn default_store() -> Self {
        Self::at(crate::platform::local_data_dir().join("NexDB").join("probe"))
    }

    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        std::fs::read(self.dir.join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("Couldn't make NexProbe's folder: {e}"))?;
        let tmp = self.dir.join(format!("{name}.tmp"));
        std::fs::write(&tmp, bytes).map_err(|e| format!("Couldn't save {name}: {e}"))?;
        std::fs::rename(&tmp, self.dir.join(name)).map_err(|e| format!("Couldn't save {name}: {e}"))
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        self.write_bytes(name, &bytes)
    }

    pub fn history(&self) -> Vec<HistoryItem> {
        self.read("history.json")
    }

    /// Adds a request to the top of history, keeping the newest `HISTORY_MAX`.
    pub fn push_history(&self, item: HistoryItem) -> Result<(), String> {
        let mut list = self.history();
        list.insert(0, item);
        list.truncate(HISTORY_MAX);
        self.write("history.json", &list)
    }

    pub fn clear_history(&self) -> Result<(), String> {
        self.write("history.json", &Vec::<HistoryItem>::new())
    }

    pub fn collections(&self) -> Vec<Collection> {
        self.read("collections.json")
    }

    pub fn save_collections(&self, list: &[Collection]) -> Result<(), String> {
        self.write("collections.json", &list)
    }

    pub fn envs(&self) -> Vec<Environment> {
        self.read("environments.json")
    }

    pub fn save_envs(&self, list: &[Environment]) -> Result<(), String> {
        self.write("environments.json", &list)
    }

    /// An environment's variables; `project_url` gives a project's address for `{{base_url}}`.
    pub fn env_vars(&self, env_id: &str, project_url: impl Fn(&str) -> Option<String>) -> HashMap<String, String> {
        let Some(env) = self.envs().into_iter().find(|e| e.id == env_id) else { return HashMap::new() };
        let mut vars: HashMap<String, String> = env.vars.into_iter().filter(|(k, _)| !k.trim().is_empty()).map(|(k, v)| (k.trim().to_string(), v)).collect();
        if !vars.contains_key("base_url") {
            if let Some(url) = env.project.as_deref().and_then(&project_url) {
                vars.insert("base_url".into(), url.trim_end_matches('/').to_string());
            }
        }
        vars
    }

    fn secrets(&self) -> HashMap<String, String> {
        std::fs::read(self.dir.join("secrets.bin"))
            .ok()
            .and_then(|b| crate::license::dpapi::unprotect(&b))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn save_secrets(&self, all: &HashMap<String, String>) -> Result<(), String> {
        let plain = serde_json::to_vec(all).map_err(|e| e.to_string())?;
        let sealed = crate::license::dpapi::protect(&plain)?;
        self.write_bytes("secrets.bin", &sealed)
    }

    pub fn secret(&self, id: &str) -> Option<String> {
        self.secrets().remove(id)
    }

    pub fn set_secret(&self, id: &str, value: &str) -> Result<(), String> {
        let mut all = self.secrets();
        all.insert(id.to_string(), value.to_string());
        self.save_secrets(&all)
    }

    pub fn delete_secret(&self, id: &str) {
        let mut all = self.secrets();
        if all.remove(id).is_some() {
            let _ = self.save_secrets(&all);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apiprobe::{Body, ProbeRequest};

    fn req(n: usize) -> ProbeRequest {
        ProbeRequest { method: "GET".into(), url: format!("http://hms.test/{n}"), query: vec![], headers: vec![], body: Body::None, ignore_cert: false, follow_redirects: true }
    }

    #[test]
    fn history_keeps_the_newest_200() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        for n in 0..205 {
            store.push_history(HistoryItem { at: n.to_string(), request: req(n), status: Some(200), elapsed_ms: Some(1) }).unwrap();
        }
        let list = store.history();
        assert_eq!(list.len(), 200);
        assert_eq!(list[0].request.url, "http://hms.test/204");
    }

    #[test]
    fn secrets_are_never_plain_text_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        store.set_secret("t1", "s3cr3t-value").unwrap();
        let raw = std::fs::read(dir.path().join("secrets.bin")).unwrap();
        assert!(!raw.windows(12).any(|w| w == b"s3cr3t-value"));
        assert_eq!(store.secret("t1").as_deref(), Some("s3cr3t-value"));
        store.delete_secret("t1");
        assert_eq!(store.secret("t1"), None);
    }

    #[test]
    fn project_environment_gets_its_base_url() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        store
            .save_envs(&[Environment { id: "e1".into(), name: "hms".into(), project: Some("hms".into()), vars: vec![("token".into(), "x".into())] }])
            .unwrap();
        let vars = store.env_vars("e1", |p| (p == "hms").then(|| "http://hms.test".to_string()));
        assert_eq!(vars.get("base_url").map(String::as_str), Some("http://hms.test"));
        assert_eq!(vars.get("token").map(String::as_str), Some("x"));
        // The user's own base_url wins.
        store
            .save_envs(&[Environment { id: "e1".into(), name: "hms".into(), project: Some("hms".into()), vars: vec![("base_url".into(), "http://x".into())] }])
            .unwrap();
        assert_eq!(store.env_vars("e1", |_| Some("http://hms.test".into())).get("base_url").map(String::as_str), Some("http://x"));
    }
}
