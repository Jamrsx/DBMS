//! The NexDB license: activated once online, then kept on this PC for offline use.
//!
//! The website signs each license with a private key only it has (Ed25519); this app holds the
//! public key, so it can check a license but never make or change one. The signed license is
//! encrypted with Windows' own per-user protection (DPAPI), so a copy on another PC or account
//! can't be read, and stored in a hidden file. The newest time the app has seen is kept with it,
//! so turning the PC clock back doesn't stretch a license.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Which website the app activates against: app/license-server.json, built into the app.
/// Change that one file (site and publicKey) when the website goes live, then rebuild.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerConfig {
    site: String,
    public_key: String,
}

fn server_config() -> &'static ServerConfig {
    static CONFIG: std::sync::OnceLock<ServerConfig> = std::sync::OnceLock::new();
    CONFIG.get_or_init(|| {
        serde_json::from_str(include_str!("../../license-server.json")).expect("app/license-server.json is valid")
    })
}

/// The website's license API. NEXDB_LICENSE_API (when running or building) wins over
/// license-server.json, for tests against another copy of the site.
pub fn api_base() -> String {
    std::env::var("NEXDB_LICENSE_API")
        .ok()
        .or_else(|| option_env!("NEXDB_LICENSE_API").map(str::to_string))
        .unwrap_or_else(|| server_config().site.clone())
        .trim_end_matches('/')
        .to_string()
}

/// The public half of the website's signing key (base64). NEXDB_LICENSE_PUBKEY, when set while
/// building, wins over license-server.json.
fn public_key_b64() -> &'static str {
    option_env!("NEXDB_LICENSE_PUBKEY").unwrap_or(&server_config().public_key)
}

/// After a license ends, NexDB keeps working this long so there's time to renew or upgrade.
const GRACE_SECS: i64 = 3 * 24 * 3600;
/// A clock more than this far behind the newest time seen counts as turned back.
const CLOCK_SLACK_SECS: i64 = 24 * 3600;
/// How long a quiet background check waits for the website.
const API_TIMEOUT: Duration = Duration::from_secs(15);

/// What a signed license says. Matches the website's LicenseToken payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Claims {
    pub v: u32,
    pub lid: u64,
    pub key_hint: String,
    pub plan: Option<String>,
    /// The reseller who sold it, if any (newer licenses only).
    #[serde(default)]
    pub seller: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub machine: String,
    pub issued_at: i64,
    pub expires_at: Option<i64>,
    pub check_by: i64,
    /// Extra app features the plan includes ("nexhost"). Older licenses have none.
    #[serde(default)]
    pub features: Vec<String>,
    /// The one-click 14-day free trial: it ends on its last day, with no grace days.
    #[serde(default)]
    pub trial: bool,
}

/// What's saved (encrypted) on this PC.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    key: String,
    token: String,
    /// The newest time this app has seen, for spotting a clock turned back.
    last_seen: i64,
    /// A message from the website to show next time (the key was turned off, moved...).
    #[serde(default)]
    notice: Option<String>,
}

/// The license state the app and the gate screen work from.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    /// No license on this PC yet.
    None { notice: Option<String> },
    /// Good to go.
    Active {
        plan: Option<String>,
        name: Option<String>,
        email: Option<String>,
        key_hint: String,
        lifetime: bool,
        expires_at: Option<i64>,
        check_by: i64,
        days_left: Option<i64>,
        features: Vec<String>,
        trial: bool,
    },
    /// Valid, but it hasn't checked in with the website for too long.
    NeedsCheckin { key_hint: String, check_by: i64 },
    /// Its time ran out, but NexDB keeps working for a few days so there's time to renew.
    Grace {
        plan: Option<String>,
        seller: Option<String>,
        name: Option<String>,
        email: Option<String>,
        key_hint: String,
        expires_at: i64,
        grace_until: i64,
        features: Vec<String>,
    },
    /// Its time ran out and the grace days are over.
    Expired { key_hint: String, expires_at: i64, plan: Option<String>, seller: Option<String>, trial: bool },
    /// The PC clock is behind the newest time NexDB has seen.
    ClockBack { key_hint: String },
}

impl Status {
    pub fn is_active(&self) -> bool {
        matches!(self, Status::Active { .. } | Status::Grace { .. })
    }
}

/// The cached state, so commands don't decrypt the file on every call.
static CACHE: Mutex<Option<Status>> = Mutex::new(None);

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `%LOCALAPPDATA%\NexDB\.nexdb-lic`: per user, hidden.
fn store_path() -> PathBuf {
    let base = crate::platform::local_data_dir();
    base.join("NexDB").join(".nexdb-lic")
}

// ---------- Signature ----------

/// Checks a signed license and returns what it says, or None when it was changed or isn't from
/// the website.
pub fn verify(token: &str, public_key_b64: &str) -> Option<Claims> {
    let (body, sig) = token.split_once('.')?;
    let key_bytes: [u8; 32] = STANDARD.decode(public_key_b64).ok()?.try_into().ok()?;
    let key = VerifyingKey::from_bytes(&key_bytes).ok()?;
    let sig = Signature::from_slice(&URL_SAFE_NO_PAD.decode(sig).ok()?).ok()?;
    key.verify_strict(body.as_bytes(), &sig).ok()?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).ok()?).ok()
}

/// The state for a stored license at `at` (seconds), on the PC with this machine hash.
fn evaluate(claims: &Claims, last_seen: i64, at: i64) -> Status {
    let hint = claims.key_hint.clone();
    if at + CLOCK_SLACK_SECS < last_seen {
        return Status::ClockBack { key_hint: hint };
    }
    let at = at.max(last_seen);
    if let Some(end) = claims.expires_at {
        let grace = if claims.trial { 0 } else { GRACE_SECS };
        if at >= end + grace {
            return Status::Expired { key_hint: hint, expires_at: end, plan: claims.plan.clone(), seller: claims.seller.clone(), trial: claims.trial };
        }
        if at >= end {
            return Status::Grace {
                plan: claims.plan.clone(),
                seller: claims.seller.clone(),
                name: claims.name.clone(),
                email: claims.email.clone(),
                key_hint: hint,
                expires_at: end,
                grace_until: end + GRACE_SECS,
                features: claims.features.clone(),
            };
        }
    }
    if at > claims.check_by {
        return Status::NeedsCheckin { key_hint: hint, check_by: claims.check_by };
    }
    Status::Active {
        plan: claims.plan.clone(),
        name: claims.name.clone(),
        email: claims.email.clone(),
        key_hint: hint,
        lifetime: claims.expires_at.is_none(),
        expires_at: claims.expires_at,
        check_by: claims.check_by,
        days_left: claims.expires_at.map(|end| ((end - at) as f64 / 86400.0).ceil() as i64),
        features: claims.features.clone(),
        trial: claims.trial,
    }
}

// ---------- This PC ----------

/// A stable id for this PC, sent hashed: Windows' MachineGuid, never the raw value.
pub fn machine_id() -> String {
    let guid = machine_guid().unwrap_or_else(|| std::env::var("COMPUTERNAME").unwrap_or_default());
    let digest = Sha256::digest(format!("nexdb-pc:{guid}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(windows)]
fn machine_guid() -> Option<String> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    let key = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(r"SOFTWARE\Microsoft\Cryptography", KEY_READ | KEY_WOW64_64KEY)
        .ok()?;
    key.get_value::<String, _>("MachineGuid").ok().filter(|g| !g.is_empty())
}

/// macOS: the hardware UUID (IOPlatformUUID). Hashed by `machine_id`, never sent raw.
#[cfg(target_os = "macos")]
fn machine_guid() -> Option<String> {
    crate::platform::unix::machine_id()
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn machine_guid() -> Option<String> {
    std::fs::read_to_string("/etc/machine-id").ok().map(|s| s.trim().to_string())
}

#[cfg(windows)]
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "This PC".to_string())
}

#[cfg(not(windows))]
pub fn device_name() -> String {
    crate::platform::unix::device_name().unwrap_or_else(|| "This Mac".to_string())
}

// ---------- Encrypted file ----------

#[cfg(windows)]
pub(crate) mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    const ENTROPY: &[u8] = b"NexDB license v1";

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: Windows filled `out` with a buffer of cbData bytes that we must LocalFree.
        unsafe {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as _);
            bytes
        }
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: all pointers are valid for the call; Windows allocates `out`.
        let ok = unsafe {
            CryptProtectData(&input, std::ptr::null(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if ok == 0 {
            return Err("Windows couldn't protect the license file.".into());
        }
        Ok(take(out))
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as above.
        let ok = unsafe {
            CryptUnprotectData(&input, std::ptr::null_mut(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        (ok != 0).then(|| take(out))
    }

    /// Windows has no keyring to be locked.
    pub fn is_locked(_data: &[u8]) -> bool {
        false
    }
}

/// macOS: the license file is encrypted with a random key kept in the user's login Keychain,
/// so the file is useless anywhere else (Windows uses DPAPI for the same). The key reaches the
/// `security` tool on its standard input, never on a command line other programs can see.
#[cfg(not(windows))]
pub(crate) mod dpapi {
    use sha2::{Digest, Sha256};
    #[cfg(target_os = "macos")]
    use std::io::Write;
    #[cfg(target_os = "macos")]
    use std::process::{Command, Stdio};

    const SERVICE: &str = "com.jamrsx.nexdb";
    const ACCOUNT: &str = "nexdb-license-key";
    /// Marks an encrypted file (older test builds wrote plain JSON).
    const MAGIC: &[u8; 4] = b"NXK1";
    /// Linux without a keyring: encrypted with a key made from this PC's machine id.
    pub const FALLBACK_MAGIC: &[u8; 4] = b"NXF1";

    /// Linux: the key used when no Secret Service (GNOME Keyring, KWallet) answers. Weaker than
    /// the keyring (anyone who can read /etc/machine-id can rebuild it), accepted in the design.
    pub fn fallback_key(machine_id: &str) -> Vec<u8> {
        Sha256::new().chain_update(b"nexdb-license-v1:").chain_update(machine_id.trim().as_bytes()).finalize().to_vec()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn unhex(s: &str) -> Option<Vec<u8>> {
        (s.len() % 2 == 0).then_some(())?;
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
    }

    #[cfg(target_os = "linux")]
    fn entry() -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, ACCOUNT).ok()
    }

    /// The keyring's answer. Anything but a clean "no entry" (locked, no service, a garbled key)
    /// is a failure, so a key that may still be there is never written over.
    #[cfg(target_os = "linux")]
    fn key_read() -> crate::license::keyplan::KeyRead {
        use crate::license::keyplan::KeyRead;
        let Some(entry) = entry() else { return KeyRead::Failed };
        match entry.get_password() {
            Ok(text) => match unhex(text.trim()) {
                Some(key) if key.len() == 32 => KeyRead::Found(key),
                _ => KeyRead::Failed,
            },
            Err(keyring::Error::NoEntry) => KeyRead::NoEntry,
            Err(_) => KeyRead::Failed,
        }
    }

    /// Uninstalling: takes the key out of the keyring.
    #[cfg(target_os = "linux")]
    pub fn forget_key() -> Result<(), String> {
        match entry().map(|e| e.delete_credential()) {
            None | Some(Ok(())) | Some(Err(keyring::Error::NoEntry)) => Ok(()),
            Some(Err(e)) => Err(e.to_string()),
        }
    }

    #[cfg(target_os = "linux")]
    fn read_key() -> Option<Vec<u8>> {
        match key_read() {
            crate::license::keyplan::KeyRead::Found(key) => Some(key),
            _ => None,
        }
    }

    /// A keyring license that can't be opened right now because the keyring is locked or failing.
    pub fn is_locked(data: &[u8]) -> bool {
        #[cfg(target_os = "linux")]
        return crate::license::keyplan::is_locked(data, key_read);
        #[cfg(not(target_os = "linux"))]
        {
            let _ = data;
            false
        }
    }

    #[cfg(target_os = "linux")]
    fn new_key() -> Result<Vec<u8>, String> {
        let mut key = vec![0u8; 32];
        getrandom::fill(&mut key).map_err(|e| format!("Couldn't make a key: {e}"))?;
        entry().ok_or("No keyring")?.set_password(&hex(&key)).map_err(|e| e.to_string())?;
        read_key().filter(|k| *k == key).ok_or_else(|| "The keyring didn't keep the license key.".to_string())
    }

    #[cfg(target_os = "macos")]
    fn read_key() -> Option<Vec<u8>> {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let key = unhex(String::from_utf8_lossy(&out.stdout).trim())?;
        (out.status.success() && key.len() == 32).then_some(key)
    }

    #[cfg(target_os = "macos")]
    fn new_key() -> Result<Vec<u8>, String> {
        let mut key = vec![0u8; 32];
        getrandom::fill(&mut key).map_err(|e| format!("Couldn't make a key: {e}"))?;
        let mut child = Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't reach the Keychain: {e}"))?;
        let line = format!("add-generic-password -U -s {SERVICE} -a {ACCOUNT} -w {}\n", hex(&key));
        child.stdin.take().ok_or("Couldn't reach the Keychain.")?.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        child.wait().map_err(|e| e.to_string())?;
        read_key().filter(|k| *k == key).ok_or_else(|| "Couldn't save the license key in the Keychain.".to_string())
    }

    /// SHA-256 in counter mode: the stream XORed over the data.
    fn stream(key: &[u8], nonce: &[u8], len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len + 32);
        let mut counter: u64 = 0;
        while out.len() < len {
            out.extend_from_slice(&Sha256::new().chain_update(key).chain_update(nonce).chain_update(counter.to_le_bytes()).finalize());
            counter += 1;
        }
        out.truncate(len);
        out
    }

    fn tag(key: &[u8], nonce: &[u8], cipher: &[u8]) -> Vec<u8> {
        Sha256::new().chain_update(b"tag").chain_update(key).chain_update(nonce).chain_update(cipher).finalize().to_vec()
    }

    pub fn seal(key: &[u8], nonce: &[u8; 16], data: &[u8]) -> Vec<u8> {
        seal_as(MAGIC, key, nonce, data)
    }

    pub fn open(key: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        open_as(MAGIC, key, sealed)
    }

    pub fn seal_as(magic: &[u8; 4], key: &[u8], nonce: &[u8; 16], data: &[u8]) -> Vec<u8> {
        let cipher: Vec<u8> = data.iter().zip(stream(key, nonce, data.len())).map(|(a, b)| a ^ b).collect();
        let mut out = magic.to_vec();
        out.extend_from_slice(nonce);
        out.extend_from_slice(&tag(key, nonce, &cipher));
        out.extend_from_slice(&cipher);
        out
    }

    pub fn open_as(magic: &[u8; 4], key: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let rest = sealed.strip_prefix(magic.as_slice())?;
        if rest.len() < 48 {
            return None;
        }
        let (nonce, rest) = rest.split_at(16);
        let (t, cipher) = rest.split_at(32);
        if tag(key, nonce, cipher) != t {
            return None;
        }
        Some(cipher.iter().zip(stream(key, nonce, cipher.len())).map(|(a, b)| a ^ b).collect())
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        {
            use crate::license::keyplan::{key_use, KeyUse};
            let key = match key_use(key_read()) {
                KeyUse::Use(k) => Some(k),
                KeyUse::Create => new_key().ok(),
                KeyUse::Fallback => None,
            };
            if let Some(key) = key {
                return Ok(seal(&key, &nonce, data));
            }
            // No keyring on this desktop, or it's locked: the machine-id key instead. The keyring
            // is left as it is, so a key still in it opens the license once it is unlocked.
            let id = crate::platform::unix::machine_id().ok_or("Couldn't read this PC's machine id.")?;
            Ok(seal_as(FALLBACK_MAGIC, &fallback_key(&id), &nonce, data))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let key = match read_key() {
                Some(k) => k,
                None => new_key()?,
            };
            Ok(seal(&key, &nonce, data))
        }
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        if data.first() == Some(&b'{') {
            // Saved in plain form by an earlier test build; it is encrypted on the next save.
            return Some(data.to_vec());
        }
        #[cfg(target_os = "linux")]
        if data.starts_with(FALLBACK_MAGIC) {
            return open_as(FALLBACK_MAGIC, &fallback_key(&crate::platform::unix::machine_id()?), data);
        }
        open(&read_key()?, data)
    }
}

#[cfg(all(test, not(windows)))]
mod keychain_file_tests {
    #[test]
    fn sealed_license_opens_only_with_its_key_and_unchanged() {
        let key = [7u8; 32];
        let sealed = super::dpapi::seal(&key, &[1u8; 16], b"{\"token\":\"abc\"}");
        assert_eq!(super::dpapi::open(&key, &sealed).as_deref(), Some(b"{\"token\":\"abc\"}".as_slice()));
        assert!(super::dpapi::open(&[8u8; 32], &sealed).is_none(), "wrong key");
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(super::dpapi::open(&key, &changed).is_none(), "tampered");
    }

    #[test]
    fn fallback_key_is_stable_per_machine() {
        let a = super::dpapi::fallback_key("0123abcd");
        assert_eq!(a.len(), 32);
        assert_eq!(a, super::dpapi::fallback_key("0123abcd"));
        assert_ne!(a, super::dpapi::fallback_key("ffff0000"));
    }

    #[test]
    fn fallback_file_opens_with_the_machine_key_only() {
        let key = super::dpapi::fallback_key("0123abcd");
        let sealed = super::dpapi::seal_as(super::dpapi::FALLBACK_MAGIC, &key, &[2u8; 16], b"{\"token\":\"x\"}");
        assert!(sealed.starts_with(b"NXF1"));
        assert_eq!(super::dpapi::open_as(super::dpapi::FALLBACK_MAGIC, &key, &sealed).as_deref(), Some(b"{\"token\":\"x\"}".as_slice()));
        // A keyring file (NXK1) is never read as a fallback file, and the other way round.
        assert!(super::dpapi::open(&key, &sealed).is_none());
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(super::dpapi::open_as(super::dpapi::FALLBACK_MAGIC, &key, &changed).is_none(), "tampered");
    }
}

/// What to do with the keyring's answer. Only a keyring that has no entry gets a new key: a
/// locked or broken one may still hold the key the saved license was sealed with.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) mod keyplan {
    pub enum KeyRead {
        Found(Vec<u8>),
        NoEntry,
        Failed,
    }

    #[derive(Debug, PartialEq)]
    pub enum KeyUse {
        Use(Vec<u8>),
        Create,
        Fallback,
    }

    pub fn key_use(read: KeyRead) -> KeyUse {
        match read {
            KeyRead::Found(key) => KeyUse::Use(key),
            KeyRead::NoEntry => KeyUse::Create,
            KeyRead::Failed => KeyUse::Fallback,
        }
    }

    /// A keyring-sealed license (NXK1) that can't be opened because the keyring failed, so it is
    /// unreadable for now, not gone.
    pub fn is_locked(data: &[u8], read: impl FnOnce() -> KeyRead) -> bool {
        data.starts_with(b"NXK1") && matches!(read(), KeyRead::Failed)
    }
}

#[cfg(test)]
mod keyplan_tests {
    #[test]
    fn only_a_missing_keyring_entry_gets_a_new_key() {
        use super::keyplan::{key_use, KeyRead, KeyUse};
        assert_eq!(key_use(KeyRead::Found(vec![1; 32])), KeyUse::Use(vec![1; 32]));
        assert_eq!(key_use(KeyRead::NoEntry), KeyUse::Create);
        // A locked or broken keyring is never written over: the saved key may still be there.
        assert_eq!(key_use(KeyRead::Failed), KeyUse::Fallback);
    }

    #[test]
    fn a_keyring_file_is_locked_only_when_the_keyring_failed() {
        use super::keyplan::{is_locked, KeyRead};
        let nxk = b"NXK1-sealed".to_vec();
        assert!(is_locked(&nxk, || KeyRead::Failed));
        assert!(!is_locked(&nxk, || KeyRead::NoEntry), "no key at all: the license is gone");
        assert!(!is_locked(&nxk, || KeyRead::Found(vec![7; 32])));
        let nxf = b"NXF1-sealed".to_vec();
        assert!(!is_locked(&nxf, || KeyRead::Failed), "fallback files don't use the keyring");
    }

}

/// One reader or writer of the license file at a time, so a read never lands mid-save and an
/// older copy can't overwrite a key that was just activated.
static FILE_LOCK: Mutex<()> = Mutex::new(());

fn file_turn() -> std::sync::MutexGuard<'static, ()> {
    FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// What's on disk. Only `Missing` means this PC has no license: a file another program is
/// holding for a moment must never turn a paying customer into a Free user.
enum Saved {
    Missing,
    Unreadable,
    Found(Stored),
}

fn read_saved(path: &std::path::Path) -> Saved {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::Missing,
        Err(_) => Saved::Unreadable,
        Ok(raw) => match dpapi::unprotect(&raw).and_then(|plain| serde_json::from_slice(&plain).ok()) {
            Some(stored) => Saved::Found(stored),
            // Sealed with a keyring key while the keyring is locked: still a license, just not now.
            None if dpapi::is_locked(&raw) => Saved::Unreadable,
            None => Saved::Missing,
        },
    }
}

fn read_stored() -> Option<Stored> {
    let _turn = file_turn();
    match read_saved(&store_path()) {
        Saved::Found(stored) => Some(stored),
        _ => None,
    }
}

/// Writes beside the file, then swaps it in, so the license is never missing or half-written.
fn replace_file(path: &std::path::Path, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let temp = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.attributes(0x2); // FILE_ATTRIBUTE_HIDDEN
    }
    let written = options
        .open(&temp)
        .and_then(|mut f| f.write_all(data).and_then(|_| f.sync_all()))
        .and_then(|_| std::fs::rename(&temp, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Couldn't save the license: {e}"));
    }
    Ok(())
}

fn write_stored_in_turn(stored: &Stored) -> Result<(), String> {
    let path = store_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let data = dpapi::protect(&serde_json::to_vec(stored).map_err(|e| e.to_string())?)?;
    replace_file(&path, &data)
}

fn write_stored(stored: &Stored) -> Result<(), String> {
    let _turn = file_turn();
    write_stored_in_turn(stored)
}

fn forget_in_turn(notice: Option<String>) {
    let _ = std::fs::remove_file(store_path());
    set_cache(Status::None { notice });
}

fn forget(notice: Option<String>) {
    let _turn = file_turn();
    forget_in_turn(notice);
}

/// The file couldn't be read right now: stay as we were.
fn unreadable_status(cached: Option<Status>) -> Status {
    cached.unwrap_or(Status::None { notice: None })
}

/// No license file. A message from the website about why it went stays visible.
fn missing_status(cached: Option<Status>) -> Status {
    match cached {
        Some(Status::None { notice }) => Status::None { notice },
        _ => Status::None { notice: None },
    }
}

fn set_cache(status: Status) {
    if let Ok(mut c) = CACHE.lock() {
        *c = Some(status);
    }
}

// ---------- State ----------

/// The license state right now, from the saved file. Also moves the "newest time seen" forward.
pub fn status() -> Status {
    let _turn = file_turn();
    let cached = || CACHE.lock().ok().and_then(|c| c.clone());
    let mut stored = match read_saved(&store_path()) {
        Saved::Found(stored) => stored,
        Saved::Unreadable => return unreadable_status(cached()),
        Saved::Missing => {
            let s = missing_status(cached());
            set_cache(s.clone());
            return s;
        }
    };
    let claims = match verify(&stored.token, public_key_b64()) {
        Some(c) if c.machine.len() == 64 => c,
        // Changed, from another site's key, or broken: start over.
        _ => {
            forget_in_turn(Some("The saved license couldn't be read. Activate it again.".into()));
            return Status::None { notice: Some("The saved license couldn't be read. Activate it again.".into()) };
        }
    };
    if let Some(notice) = stored.notice.take() {
        let _ = write_stored_in_turn(&stored);
        let s = Status::None { notice: Some(notice) };
        set_cache(s.clone());
        return s;
    }
    let at = now();
    let s = evaluate(&claims, stored.last_seen, at);
    if at > stored.last_seen && !matches!(s, Status::ClockBack { .. }) {
        stored.last_seen = at;
        let _ = write_stored_in_turn(&stored);
    }
    set_cache(s.clone());
    s
}

/// For commands that should only run with a license (starting services, installing...).
/// Every minute: re-reads the license so it ends on time while NexDB is open. Says so once with
/// a Windows notification when it ends (grace days start) and once when the grace days are over,
/// and tells the window (`license-changed`) so it can show the renew screen.
pub fn watch_end(app: tauri::AppHandle) {
    use tauri::Emitter;
    std::thread::spawn(move || {
        let mut last = status();
        loop {
            std::thread::sleep(Duration::from_secs(60));
            let now_status = status();
            let changed = std::mem::discriminant(&now_status) != std::mem::discriminant(&last);
            // Lost NexHost (ended, signed out, other plan): public links stop right away.
            let lost_nexhost = feature_error(&last, "nexhost").is_none() && feature_error(&now_status, "nexhost").is_some();
            if lost_nexhost {
                crate::lose_nexhost(&app);
            }
            if now_status.is_active() != last.is_active() {
                crate::apply_mode(&app);
            }
            if changed || lost_nexhost {
                match &now_status {
                    Status::Grace { grace_until, .. } => crate::tray::notify(
                        &app,
                        "Your NexDB license has ended",
                        &format!("NexDB keeps working for {} more. Open NexDB to renew or upgrade.", time_left(grace_until - now())),
                    ),
                    Status::Expired { trial, .. } => crate::tray::notify(
                        &app,
                        if *trial { "Your 14-day free trial ended" } else { "NexDB is now in Free mode" },
                        "Your projects and databases are safe. Open NexDB to renew or upgrade.",
                    ),
                    _ => {}
                }
                let _ = app.emit("license-changed", &now_status);
            }
            last = now_status;
        }
    });
}

/// "2 days", "5 hours", "12 minutes".
fn time_left(secs: i64) -> String {
    let (n, unit) = match secs.max(0) {
        s if s >= 86_400 => ((s as f64 / 86_400.0).ceil() as i64, "day"),
        s if s >= 3_600 => ((s as f64 / 3_600.0).ceil() as i64, "hour"),
        s => (((s as f64) / 60.0).ceil().max(1.0) as i64, "minute"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// Shown when a feature needs a plan this license doesn't have.
pub const NEXHOST_LOCKED: &str = "NexHost and public links come with plans that include NexHost, like the 4-year plan.";

/// Why `name` can't be used with this license state, or None when it can.
fn feature_error(status: &Status, name: &str) -> Option<String> {
    let features = match status {
        Status::Active { features, .. } | Status::Grace { features, .. } => features,
        _ => return Some("NexDB needs an active license for this. Open NexDB to activate it.".into()),
    };
    if features.iter().any(|f| f == name) {
        None
    } else if name == "nexhost" {
        Some(NEXHOST_LOCKED.into())
    } else {
        Some("Your plan doesn't include this.".into())
    }
}

fn current_status() -> Status {
    let cached = CACHE.lock().ok().and_then(|c| c.clone());
    cached.unwrap_or_else(status)
}

/// Full NexDB: a working license or trial, or a license within its grace days. Anything else is Free.
#[cfg(not(test))]
pub fn is_full() -> bool {
    current_status().is_active()
}

/// Tests run as Full and never read or update this computer's real license file.
#[cfg(test)]
pub fn is_full() -> bool {
    true
}

/// Whether this license's plan includes an app feature, like "nexhost".
pub fn has_feature(name: &str) -> bool {
    feature_error(&current_status(), name).is_none()
}

/// Ok when the license is active and its plan includes `name`; else a plain message.
pub fn require_feature(name: &str) -> Result<(), String> {
    feature_error(&current_status(), name).map_or(Ok(()), Err)
}

pub fn require() -> Result<(), String> {
    let cached = CACHE.lock().ok().and_then(|c| c.clone());
    let s = cached.unwrap_or_else(status);
    if s.is_active() {
        Ok(())
    } else {
        Err("NexDB needs an active license for this. Open NexDB to activate it.".into())
    }
}

// ---------- Website calls ----------

/// The website's answer, as the gate screen needs it.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Outcome {
    pub ok: bool,
    pub status: Option<Status>,
    pub code: Option<String>,
    pub message: Option<String>,
    /// For "other_device": the PC it's on now, and how many moves are left this month.
    pub device: Option<String>,
    pub moves_left: Option<i64>,
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(API_TIMEOUT)
        .user_agent(concat!("NexDB/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// Percent-encodes a query value.
fn url_encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The plans people can buy, from the website, for the renew-or-upgrade screen.
pub async fn plans(current: Option<String>) -> Result<serde_json::Value, String> {
    let res = client()?
        // The person's own plan is always listed, so it can be renewed.
        .get(format!("{}/api/v1/plans?current={}", api_base(), url_encode(&current.unwrap_or_default())))
        .header("Accept", "application/json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "Couldn't load the plans. Check your internet connection.".to_string())?;
    res.json::<serde_json::Value>().await.map_err(|e| e.to_string())
}

async fn post(path: &str, body: serde_json::Value) -> Result<(u16, serde_json::Value), String> {
    let res = client()?
        .post(format!("{}/api/v1/licenses/{path}", api_base()))
        .header("Accept", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|_| "NexDB couldn't reach the license server. Check your internet connection and try again.".to_string())?;
    let code = res.status().as_u16();
    let json = res.json::<serde_json::Value>().await.unwrap_or(serde_json::Value::Null);
    Ok((code, json))
}

fn failure(json: &serde_json::Value, fallback: &str) -> Outcome {
    let message = json["message"].as_str().map(str::to_string).or_else(|| {
        // Laravel validation errors: the first message.
        json["errors"].as_object().and_then(|m| m.values().next()).and_then(|v| v[0].as_str()).map(str::to_string)
    });
    Outcome {
        ok: false,
        code: json["code"].as_str().map(str::to_string),
        message: Some(message.unwrap_or_else(|| fallback.to_string())),
        device: json["device"].as_str().map(str::to_string),
        moves_left: json["moves_left"].as_i64(),
        ..Default::default()
    }
}

/// Saves a license the website just signed, after checking it really is for this PC.
fn accept(key: &str, json: &serde_json::Value) -> Outcome {
    let Some(token) = json["token"].as_str() else {
        return failure(json, "The license server sent an answer NexDB doesn't understand.");
    };
    let Some(claims) = verify(token, public_key_b64()) else {
        return failure(&serde_json::Value::Null, "The license couldn't be verified. Make sure NexDB is up to date.");
    };
    let stored = Stored { key: key.trim().to_uppercase(), token: token.to_string(), last_seen: now().max(claims.issued_at), notice: None };
    if let Err(e) = write_stored(&stored) {
        return Outcome { ok: false, message: Some(e), ..Default::default() };
    }
    Outcome { ok: true, status: Some(status()), moves_left: json["moves_left"].as_i64(), ..Default::default() }
}

/// Signs in with the NexDB account (email and password) instead of a key: the website puts the
/// account's license on this PC. `move_here` moves it from another PC (uses one of the monthly moves).
pub async fn sign_in(email: &str, password: &str, move_here: bool) -> Outcome {
    let body = serde_json::json!({
        "email": email.trim(),
        "password": password,
        "machine_id": machine_id(),
        "device_name": device_name(),
        "app_version": env!("CARGO_PKG_VERSION"),
        "move": move_here,
    });
    match post("signin", body).await {
        Ok((200, json)) => match json["key"].as_str() {
            Some(key) => accept(key, &json),
            None => failure(&json, "The license server sent an answer NexDB doesn't understand."),
        },
        Ok((_, json)) => failure(&json, "Couldn't sign in."),
        Err(e) => Outcome { ok: false, code: Some("offline".into()), message: Some(e), ..Default::default() },
    }
}

/// Activates a key on this PC. The first activation makes the person's NexDB account with this
/// email and password. `move_here` moves it from another PC (uses one of the monthly moves).
pub async fn activate(key: &str, name: &str, email: &str, password: &str, move_here: bool) -> Outcome {
    let body = serde_json::json!({
        "key": key.trim(),
        "machine_id": machine_id(),
        "device_name": device_name(),
        "name": name.trim(),
        "email": email.trim(),
        "password": password,
        "app_version": env!("CARGO_PKG_VERSION"),
        "move": move_here,
    });
    match post("activate", body).await {
        Ok((200, json)) => accept(key, &json),
        Ok((_, json)) => failure(&json, "The key couldn't be activated."),
        Err(e) => Outcome { ok: false, code: Some("offline".into()), message: Some(e), ..Default::default() },
    }
}

/// Starts the one-click 14-day free trial, once per computer. Sends only the hashed computer id
/// and the app version: no name, email or device name.
pub async fn start_trial() -> Outcome {
    let body = serde_json::json!({ "machine_id": machine_id(), "app_version": env!("CARGO_PKG_VERSION") });
    match post("trial", body).await {
        Ok((200, json)) => match json["key"].as_str() {
            Some(key) => accept(key, &json),
            None => failure(&json, "The license server sent an answer NexDB doesn't understand."),
        },
        Ok((_, json)) => failure(&json, "The free trial couldn't be started."),
        Err(e) => Outcome { ok: false, code: Some("offline".into()), message: Some(e), ..Default::default() },
    }
}

/// The quiet check-in. Online: refreshes the license, or ends it if the website says it was
/// turned off or moved. Offline: nothing changes.
pub async fn check_in() -> Outcome {
    let Some(stored) = read_stored() else {
        return Outcome { ok: true, status: Some(status()), ..Default::default() };
    };
    let body = serde_json::json!({ "key": stored.key, "machine_id": machine_id(), "app_version": env!("CARGO_PKG_VERSION") });
    match post("check", body).await {
        Ok((200, json)) => accept(&stored.key, &json),
        Ok((code, json)) if matches!(json["code"].as_str(), Some("revoked" | "moved" | "lapsed" | "not_found")) || code == 404 => {
            let out = failure(&json, "This license can no longer be used on this PC.");
            forget(out.message.clone());
            Outcome { status: Some(status()), ..out }
        }
        // Server trouble or too many tries: keep what's saved.
        Ok(_) | Err(_) => Outcome { ok: true, status: Some(status()), code: Some("offline".into()), ..Default::default() },
    }
}

/// Frees the key from this PC so it can be activated on another one.
pub async fn unlink() -> Outcome {
    let Some(stored) = read_stored() else {
        return Outcome { ok: true, status: Some(status()), ..Default::default() };
    };
    match post("unlink", serde_json::json!({ "key": stored.key, "machine_id": machine_id() })).await {
        Ok((200, json)) => {
            forget(None);
            Outcome { ok: true, status: Some(status()), moves_left: json["moves_left"].as_i64(), ..Default::default() }
        }
        Ok((_, json)) => failure(&json, "The key couldn't be unlinked."),
        Err(e) => Outcome { ok: false, code: Some("offline".into()), message: Some(e), ..Default::default() },
    }
}

/// Why `new_key` can't replace the key on this PC, if it can't.
fn change_check(old_key: Option<&str>, new_key: &str) -> Result<(), String> {
    let norm = |k: &str| k.trim().to_uppercase();
    if norm(new_key).is_empty() {
        return Err("Type the new license key.".into());
    }
    if old_key.is_some_and(|old| norm(old) == norm(new_key)) {
        return Err("That key is already the license on this PC.".into());
    }
    Ok(())
}

/// Puts another key on this PC (an upgrade, a renewal, a new plan) for the same NexDB account.
/// When it works, the old key is freed from this PC so it doesn't keep the PC's place.
pub async fn change(new_key: &str, password: &str, move_here: bool) -> Outcome {
    let old = read_stored();
    if let Err(e) = change_check(old.as_ref().map(|o| o.key.as_str()), new_key) {
        return Outcome { ok: false, message: Some(e), ..Default::default() };
    }
    let (name, email) = match status() {
        Status::Active { name, email, .. } | Status::Grace { name, email, .. } => (name.unwrap_or_default(), email.unwrap_or_default()),
        _ => (String::new(), String::new()),
    };
    if email.is_empty() {
        return Outcome { ok: false, message: Some("Sign out of this PC first, then activate the new key.".into()), ..Default::default() };
    }
    let out = activate(new_key, &name, &email, password, move_here).await;
    if out.ok {
        if let Some(old) = old {
            // Best effort: the new key already works here either way.
            let _ = post("unlink", serde_json::json!({ "key": old.key, "machine_id": machine_id() })).await;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_to_the_same_key_is_refused() {
        assert!(change_check(Some("NEXDB-AAAA-BBBB-CCCC-DDDD"), " nexdb-aaaa-bbbb-cccc-dddd ").unwrap_err().contains("already"));
        assert!(change_check(Some("NEXDB-AAAA-BBBB-CCCC-DDDD"), "").is_err());
        assert!(change_check(Some("NEXDB-AAAA-BBBB-CCCC-DDDD"), "NEXDB-EEEE-BBBB-CCCC-DDDD").is_ok());
        assert!(change_check(None, "NEXDB-EEEE-BBBB-CCCC-DDDD").is_ok());
    }
    use ed25519_dalek::{Signer, SigningKey};

    fn signed(claims: &Claims) -> (String, String) {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).unwrap());
        let sig = key.sign(body.as_bytes());
        (format!("{body}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes())), STANDARD.encode(key.verifying_key().to_bytes()))
    }

    fn claims(expires_at: Option<i64>) -> Claims {
        Claims {
            v: 1,
            lid: 4,
            key_hint: "7KQ2".into(),
            plan: Some("6 months".into()),
            seller: Some("Alpha Shop".into()),
            name: Some("Maria".into()),
            email: Some("maria@example.com".into()),
            machine: "a".repeat(64),
            issued_at: 1_000,
            expires_at,
            check_by: 1_000 + 30 * 86400,
            features: vec![],
            trial: false,
        }
    }

    fn active_status(features: Vec<String>) -> Status {
        Status::Active {
            plan: Some("4 years".into()),
            name: None,
            email: None,
            key_hint: "7KQ2".into(),
            lifetime: false,
            expires_at: Some(5_000_000),
            check_by: 2_000,
            days_left: Some(10),
            features,
            trial: false,
        }
    }

    #[test]
    fn saving_replaces_the_file_in_one_step_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".nexdb-lic");
        replace_file(&path, b"first").unwrap();
        replace_file(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn only_a_missing_file_means_no_license() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(read_saved(&dir.path().join("nope")), Saved::Missing));
        // A folder in its place can't be read: a read error, not "no license".
        assert!(matches!(read_saved(dir.path()), Saved::Unreadable));
    }

    #[test]
    fn a_read_error_keeps_the_last_status() {
        let active = active_status(vec![]);
        assert_eq!(unreadable_status(Some(active.clone())), active);
        assert_eq!(unreadable_status(None), Status::None { notice: None });
    }

    #[test]
    fn the_websites_message_stays_after_the_license_is_removed() {
        let moved = Status::None { notice: Some("This key was moved to another PC.".into()) };
        assert_eq!(missing_status(Some(moved.clone())), moved);
        assert_eq!(missing_status(Some(active_status(vec![]))), Status::None { notice: None });
        assert_eq!(missing_status(None), Status::None { notice: None });
    }

    #[test]
    fn a_trial_has_no_grace_days() {
        let mut c = claims(Some(5_000_000));
        c.trial = true;
        assert!(matches!(evaluate(&c, 1_000, 2_000), Status::Active { trial: true, .. }));
        assert!(matches!(evaluate(&c, 1_000, 5_000_000), Status::Expired { trial: true, .. }));
    }

    #[test]
    fn paid_licenses_keep_three_grace_days() {
        let c = claims(Some(5_000_000));
        assert!(matches!(evaluate(&c, 1_000, 5_000_000), Status::Grace { .. }));
        assert!(matches!(evaluate(&c, 1_000, 5_000_000 + GRACE_SECS), Status::Expired { trial: false, .. }));
    }

    #[test]
    fn tokens_from_before_trials_are_not_trials() {
        let old = serde_json::json!({"v":1,"lid":4,"key_hint":"7KQ2","plan":"6 months","name":null,"email":null,
            "machine":"a","issued_at":1000,"expires_at":null,"check_by":2000});
        assert!(!serde_json::from_value::<Claims>(old).unwrap().trial);
    }

    #[test]
    fn features_come_from_the_token_and_old_tokens_have_none() {
        let mut c = claims(Some(5_000_000));
        c.features = vec!["nexhost".into()];
        let (token, public) = signed(&c);
        assert_eq!(verify(&token, &public).unwrap().features, vec!["nexhost".to_string()]);

        // A token signed before features existed has no "features" key.
        let old = serde_json::json!({"v":1,"lid":4,"key_hint":"7KQ2","plan":"6 months","name":null,"email":null,
            "machine":"a","issued_at":1000,"expires_at":null,"check_by":2000});
        let parsed: Claims = serde_json::from_value(old).unwrap();
        assert!(parsed.features.is_empty());
    }

    #[test]
    fn require_feature_says_which_plan() {
        assert_eq!(feature_error(&active_status(vec![]), "nexhost"), Some("NexHost and public links come with plans that include NexHost, like the 4-year plan.".into()));
        assert_eq!(feature_error(&active_status(vec!["nexhost".into()]), "nexhost"), None);
        assert!(feature_error(&Status::None { notice: None }, "nexhost").unwrap().contains("active license"));
    }

    #[test]
    fn a_signed_license_is_read_and_a_changed_one_is_refused() {
        let (token, public) = signed(&claims(Some(5_000_000)));
        assert_eq!(verify(&token, &public), Some(claims(Some(5_000_000))));

        // Push the end date out without the website's key: the signature no longer matches.
        let (_, sig) = token.split_once('.').unwrap();
        let forged_body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims(Some(9_999_999_999))).unwrap());
        assert_eq!(verify(&format!("{forged_body}.{sig}"), &public), None);
        assert_eq!(verify("garbage", &public), None);
    }

    #[test]
    fn states_follow_the_dates() {
        let c = claims(Some(5_000_000));
        assert!(evaluate(&c, 1_000, 2_000).is_active());
        assert!(matches!(evaluate(&c, 1_000, c.check_by + 1), Status::NeedsCheckin { .. }));
        // Ended: 3 days of grace (still works), then expired.
        let grace = evaluate(&c, 1_000, 5_000_001);
        assert!(grace.is_active() && matches!(grace, Status::Grace { grace_until: 5_259_200, .. }));
        assert!(matches!(evaluate(&c, 1_000, 5_000_000 + GRACE_SECS), Status::Expired { .. }));
        assert!(!evaluate(&c, 1_000, 5_000_000 + GRACE_SECS).is_active());
        assert!(matches!(evaluate(&claims(None), 1_000, 2_000), Status::Active { lifetime: true, .. }));
    }

    #[test]
    fn turning_the_clock_back_is_noticed() {
        let c = claims(Some(2_000_000));
        assert!(matches!(evaluate(&c, 500_000, 100_000), Status::ClockBack { .. }));
        // A small difference (time zone, a resync) is fine.
        assert!(evaluate(&c, 500_000, 500_000 - 3600).is_active());
    }

    #[test]
    fn the_machine_id_is_a_stable_hash() {
        let a = machine_id();
        assert_eq!(a.len(), 64);
        assert_eq!(a, machine_id());
    }

    /// The whole flow against a real NexDB website (run by hand):
    /// NEXDB_LICENSE_API=http://127.0.0.1:8011 NEXDB_TEST_KEY=NEXDB-... cargo test --lib real_license_flow -- --ignored
    /// Uses a throwaway folder instead of this PC's real license file.
    #[test]
    #[ignore]
    fn real_license_flow() {
        let key = std::env::var("NEXDB_TEST_KEY").expect("NEXDB_TEST_KEY");
        let dir = std::env::temp_dir().join(format!("nexdb-license-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: this ignored test runs alone (by name), before any other thread reads it.
        unsafe { std::env::set_var("LOCALAPPDATA", &dir) };

        assert!(matches!(status(), Status::None { .. }));
        assert!(require().is_err());

        let bad = tauri::async_runtime::block_on(activate("NEXDB-AAAA-BBBB-CCCC-DDDD", "Test Person", "test@example.com", "test-pass-123", false));
        assert!(!bad.ok);
        assert_eq!(bad.code.as_deref(), Some("not_found"), "{bad:?}");

        let out = tauri::async_runtime::block_on(activate(&key, "Test Person", "test@example.com", "test-pass-123", false));
        assert!(out.ok, "{out:?}");
        assert!(status().is_active());
        assert!(require().is_ok());

        // The saved file is encrypted and hidden: the key isn't readable in it.
        let raw = std::fs::read(store_path()).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains(&key));
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            assert_ne!(std::fs::metadata(store_path()).unwrap().file_attributes() & 0x2, 0, "hidden");
        }

        let checked = tauri::async_runtime::block_on(check_in());
        assert!(checked.ok && checked.code.is_none(), "{checked:?}");

        let freed = tauri::async_runtime::block_on(unlink());
        assert!(freed.ok, "{freed:?}");
        assert!(matches!(status(), Status::None { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn windows_protection_round_trips() {
        let secret = b"NEXDB-AAAA-BBBB-CCCC-DDDD";
        let sealed = dpapi::protect(secret).unwrap();
        assert_ne!(&sealed[..], &secret[..]);
        assert_eq!(dpapi::unprotect(&sealed).unwrap(), secret);
    }
}
