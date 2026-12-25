//! NexProbe's saved data (paid): history, collections, environments and sealed secrets, in
//! NexDB's own app data, never in a project folder.
//! Design: docs/superpowers/specs/2026-12-13-nexdb-0.6.5-design.md

use crate::apiprobe::{Auth, ProbeRequest};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

/// How many sent requests history keeps.
pub const HISTORY_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub at: String,
    pub request: ProbeRequest,
    /// The sign-in it was sent with (the secret's id, never the secret).
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub env: Option<String>,
    pub status: Option<u16>,
    pub elapsed_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<SavedRequest>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

/// One change to the saved files at a time, whichever window or request makes it.
static SAVING: Mutex<()> = Mutex::new(());

fn saving() -> MutexGuard<'static, ()> {
    SAVING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts one window's changes (`base`, what it had loaded, to `mine`) onto what is on disk now, so
/// another window's additions, edits and deletions stay. `both` joins an item changed in both.
fn merge<T: Clone + PartialEq>(disk: Vec<T>, base: &[T], mine: &[T], id: fn(&T) -> &str, both: impl Fn(T, Option<&T>, &T) -> T) -> Vec<T> {
    let find = |list: &[T], wanted: &str| list.iter().find(|x| id(x) == wanted).cloned();
    let on_disk: Vec<String> = disk.iter().map(|d| id(d).to_string()).collect();
    let mut out = Vec::new();
    for d in disk {
        let was = find(base, id(&d));
        match find(mine, id(&d)) {
            Some(m) => out.push(both(d, was.as_ref(), &m)),
            // Deleted in this window, unless this window never knew it.
            None if was.is_some() => {}
            None => out.push(d),
        }
    }
    // New here, or deleted in another window but changed in this one.
    out.extend(mine.iter().filter(|m| !on_disk.iter().any(|d| d == id(m)) && find(base, id(m)).as_ref() != Some(*m)).cloned());
    out
}

/// This window's version when it changed the item, otherwise what is on disk.
fn newest<T: Clone + PartialEq>(disk: T, was: Option<&T>, mine: &T) -> T {
    if was == Some(mine) { disk } else { mine.clone() }
}

/// Why the saved tokens can't be read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unreadable {
    /// The keyring is locked: they are there, just not now.
    Locked,
    Damaged,
}

pub const LOCKED_MESSAGE: &str =
    "Your saved tokens are locked with your computer's keyring. Unlock your keyring (logging out and in does it), then try again.";

fn open_secrets(sealed: &[u8], unseal: impl Fn(&[u8]) -> Option<Vec<u8>>, locked: impl Fn(&[u8]) -> bool) -> Result<HashMap<String, String>, Unreadable> {
    match unseal(sealed) {
        Some(plain) => serde_json::from_slice(&plain).map_err(|_| Unreadable::Damaged),
        None if locked(sealed) => Err(Unreadable::Locked),
        None => Err(Unreadable::Damaged),
    }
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

    /// For a change: a file that can't be read is moved aside first, so saving never destroys it.
    fn read_to_change<T: DeserializeOwned + Default>(&self, name: &str) -> Result<T, String> {
        let bytes = match std::fs::read(self.dir.join(name)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => return Err(format!("Couldn't open {name}: {e}")),
        };
        match serde_json::from_slice(&bytes) {
            Ok(v) => Ok(v),
            Err(_) => self.set_aside(name).map(|_| T::default()),
        }
    }

    fn set_aside(&self, name: &str) -> Result<(), String> {
        let stamp = time::OffsetDateTime::now_utc().unix_timestamp_nanos();
        std::fs::rename(self.dir.join(name), self.dir.join(format!("{name}.damaged-{stamp}"))).map_err(|e| format!("Couldn't save {name}: {e}"))
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("Couldn't make NexProbe's folder: {e}"))?;
        static N: AtomicU32 = AtomicU32::new(1);
        let tmp = self.dir.join(format!("{name}.{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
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
        let _one = saving();
        let mut list: Vec<HistoryItem> = self.read_to_change("history.json")?;
        list.insert(0, item);
        list.truncate(HISTORY_MAX);
        self.write("history.json", &list)
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let _one = saving();
        self.write("history.json", &Vec::<HistoryItem>::new())
    }

    pub fn collections(&self) -> Vec<Collection> {
        self.read("collections.json")
    }

    /// Saves a window's changes from `base` (what it had) to `mine`; returns the list as it is now.
    pub fn save_collections(&self, base: &[Collection], mine: &[Collection]) -> Result<Vec<Collection>, String> {
        let _one = saving();
        let disk: Vec<Collection> = self.read_to_change("collections.json")?;
        let now = merge(disk, base, mine, |c| &c.id, |d, was, m| {
            let old = was.map_or(&[][..], |w| &w.items);
            Collection {
                name: if was.is_some_and(|w| w.name == m.name) { d.name } else { m.name.clone() },
                items: merge(d.items, old, &m.items, |i| &i.id, newest),
                id: d.id,
            }
        });
        self.write("collections.json", &now)?;
        Ok(now)
    }

    pub fn envs(&self) -> Vec<Environment> {
        self.read("environments.json")
    }

    /// Like `save_collections`.
    pub fn save_envs(&self, base: &[Environment], mine: &[Environment]) -> Result<Vec<Environment>, String> {
        let _one = saving();
        let now = merge(self.read_to_change("environments.json")?, base, mine, |e| &e.id, newest);
        self.write("environments.json", &now)?;
        Ok(now)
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

    fn secrets(&self) -> Result<HashMap<String, String>, Unreadable> {
        match std::fs::read(self.dir.join("secrets.bin")) {
            Ok(b) => open_secrets(&b, crate::license::dpapi::unprotect, crate::license::dpapi::is_locked),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(_) => Err(Unreadable::Damaged),
        }
    }

    fn save_secrets(&self, all: &HashMap<String, String>) -> Result<(), String> {
        let plain = serde_json::to_vec(all).map_err(|e| e.to_string())?;
        let sealed = crate::license::dpapi::protect(&plain)?;
        self.write_bytes("secrets.bin", &sealed)
    }

    /// A saved token; `None` when none was saved under this id.
    pub fn secret(&self, id: &str) -> Result<Option<String>, String> {
        match self.secrets() {
            Ok(mut all) => Ok(all.remove(id)),
            Err(Unreadable::Locked) => Err(LOCKED_MESSAGE.into()),
            Err(Unreadable::Damaged) => Err("Your saved tokens can't be opened on this computer. Type the token again on the Auth tab and press Save.".into()),
        }
    }

    pub fn set_secret(&self, id: &str, value: &str) -> Result<(), String> {
        let _one = saving();
        let mut all = match self.secrets() {
            Ok(all) => all,
            Err(Unreadable::Locked) => return Err(LOCKED_MESSAGE.into()),
            Err(Unreadable::Damaged) => self.set_aside("secrets.bin").map(|_| HashMap::new())?,
        };
        all.insert(id.to_string(), value.to_string());
        self.save_secrets(&all)
    }

    pub fn delete_secret(&self, id: &str) {
        let _one = saving();
        let Ok(mut all) = self.secrets() else { return };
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

    fn item(n: usize) -> HistoryItem {
        HistoryItem { at: n.to_string(), request: req(n), auth: Auth::None, env: None, status: Some(200), elapsed_ms: Some(1) }
    }

    #[test]
    fn history_keeps_the_newest_200() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        for n in 0..205 {
            store.push_history(item(n)).unwrap();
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
        assert_eq!(store.secret("t1").unwrap().as_deref(), Some("s3cr3t-value"));
        store.delete_secret("t1");
        assert_eq!(store.secret("t1").unwrap(), None);
    }

    #[test]
    fn project_environment_gets_its_base_url() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        store
            .save_envs(&[], &[Environment { id: "e1".into(), name: "hms".into(), project: Some("hms".into()), vars: vec![("token".into(), "x".into())] }])
            .unwrap();
        let vars = store.env_vars("e1", |p| (p == "hms").then(|| "http://hms.test".to_string()));
        assert_eq!(vars.get("base_url").map(String::as_str), Some("http://hms.test"));
        assert_eq!(vars.get("token").map(String::as_str), Some("x"));
        // The user's own base_url wins.
        store
            .save_envs(&[], &[Environment { id: "e1".into(), name: "hms".into(), project: Some("hms".into()), vars: vec![("base_url".into(), "http://x".into())] }])
            .unwrap();
        assert_eq!(store.env_vars("e1", |_| Some("http://hms.test".into())).get("base_url").map(String::as_str), Some("http://x"));
    }

    fn saved(id: &str) -> SavedRequest {
        SavedRequest { id: id.into(), name: id.into(), request: req(1), auth: Auth::None, env: None }
    }

    #[test]
    fn two_windows_saving_keep_each_others_requests() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let start = vec![Collection { id: "c".into(), name: "API".into(), items: vec![saved("old")] }];
        store.save_collections(&[], &start).unwrap();
        // Both windows loaded `start`. One adds a request, the other renames the folder and deletes "old".
        let mut one = start.clone();
        one[0].items.push(saved("new"));
        store.save_collections(&start, &one).unwrap();
        let mut two = start.clone();
        two[0].name = "Shop API".into();
        two[0].items.clear();
        let merged = store.save_collections(&start, &two).unwrap();
        assert_eq!(merged, store.collections());
        assert_eq!(merged[0].name, "Shop API");
        assert_eq!(merged[0].items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["new"]);
    }

    #[test]
    fn environments_merge_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let env = |id: &str, name: &str| Environment { id: id.into(), name: name.into(), project: None, vars: vec![] };
        let start = vec![env("a", "A"), env("b", "B")];
        store.save_envs(&[], &start).unwrap();
        store.save_envs(&start, &[env("a", "A2"), env("b", "B")]).unwrap();
        let merged = store.save_envs(&start, &[env("a", "A")]).unwrap();
        assert_eq!(merged, vec![env("a", "A2")], "the other window's rename stays, b was deleted here");
    }

    #[test]
    fn sends_at_the_same_time_all_reach_history() {
        let dir = tempfile::tempdir().unwrap();
        std::thread::scope(|s| {
            for n in 0..16 {
                let store = Store::at(dir.path().to_path_buf());
                s.spawn(move || store.push_history(item(n)).unwrap());
            }
        });
        assert_eq!(Store::at(dir.path().to_path_buf()).history().len(), 16);
    }

    #[test]
    fn a_damaged_file_is_kept_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        std::fs::write(dir.path().join("collections.json"), b"[{ half a file").unwrap();
        store.save_collections(&[], &[Collection { id: "c".into(), name: "API".into(), items: vec![] }]).unwrap();
        let aside = std::fs::read_dir(dir.path()).unwrap().flatten().find(|e| e.file_name().to_string_lossy().contains("damaged")).unwrap();
        assert_eq!(std::fs::read(aside.path()).unwrap(), b"[{ half a file");
        assert_eq!(store.collections().len(), 1);
    }

    #[test]
    fn a_locked_keyring_never_overwrites_the_saved_tokens() {
        assert_eq!(open_secrets(b"sealed", |_| None, |_| true).unwrap_err(), Unreadable::Locked);
        assert_eq!(open_secrets(b"sealed", |_| None, |_| false).unwrap_err(), Unreadable::Damaged);
        let ok = open_secrets(b"sealed", |_| Some(br#"{"a":"1"}"#.to_vec()), |_| false).unwrap();
        assert_eq!(ok.get("a").map(String::as_str), Some("1"));
        assert!(LOCKED_MESSAGE.contains("Unlock"));
    }

    #[test]
    fn history_from_before_sign_in_was_kept_still_opens() {
        let old = r#"{"at":"x","request":{"method":"GET","url":"u"},"status":200,"elapsedMs":1}"#;
        let h: HistoryItem = serde_json::from_str(old).unwrap();
        assert_eq!((h.auth, h.env), (Auth::None, None));
    }
}
