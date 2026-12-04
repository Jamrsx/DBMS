//! Linux-only admin actions: letting NexDB's servers use ports 80 and 443 (one password
//! prompt, kept for good), and trusting NexDB's HTTPS certificate in the system store, Chrome
//! and Firefox. The pure helpers compile on every OS so their tests run everywhere.
//! Design: docs/superpowers/specs/2026-12-04-nexdb-linux-design.md

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::path::{Path, PathBuf};

/// Where the port setting goes; `sysctl --system` reads it now and at every start.
pub const SYSCTL_FILE: &str = "/etc/sysctl.d/60-nexdb-ports.conf";
/// The lowest port normal programs may use. Linux's own default is 1024.
const PORT_START: &str = "/proc/sys/net/ipv4/ip_unprivileged_port_start";

/// What NexDB writes to `SYSCTL_FILE`.
pub fn sysctl_file_text() -> &'static str {
    "net.ipv4.ip_unprivileged_port_start=80\n"
}

/// Whether ports 80 and up are open to normal programs, from `PORT_START`'s contents.
pub fn low_ports_from(text: &str) -> bool {
    text.trim().parse::<u32>().is_ok_and(|start| start <= 80)
}

/// The web servers' ports: 80 when allowed, else 8080 (nginx one above when Apache has it).
pub fn web_ports(low_ok: bool, has_apache: bool) -> (u16, u16) {
    let main = if low_ok { 80 } else { 8080 };
    (main, if has_apache { if low_ok { 8080 } else { 8081 } } else { main })
}

/// The HTTPS port: 443 when allowed, else 8443.
pub fn https_port(low_ok: bool) -> u16 {
    if low_ok { 443 } else { 8443 }
}

/// Firefox profile folders that hold a certificate database (`cert9.db`), from Firefox's
/// usual places (the .deb and the Ubuntu snap).
pub fn firefox_profiles(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for base in [home.join(".mozilla/firefox"), home.join("snap/firefox/common/.mozilla/firefox")] {
        let Ok(entries) = std::fs::read_dir(&base) else { continue };
        let mut found: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.join("cert9.db").is_file()).collect();
        found.sort();
        out.extend(found);
    }
    out
}

/// The admin command that installs NexDB's CA in the system store.
pub fn system_trust_script(ca_pem: &str) -> String {
    use crate::platform::sh_quote;
    format!(
        "mkdir -p /usr/local/share/ca-certificates && cp {} /usr/local/share/ca-certificates/nexdb-local-ca.crt && update-ca-certificates",
        sh_quote(ca_pem)
    )
}

#[cfg(target_os = "linux")]
pub fn low_ports_allowed() -> bool {
    std::fs::read_to_string(PORT_START).map(|t| low_ports_from(&t)).unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
pub fn low_ports_allowed() -> bool {
    true
}

/// One password prompt: writes `SYSCTL_FILE` and applies it.
#[cfg(target_os = "linux")]
pub fn allow_low_ports() -> Result<(), String> {
    use crate::platform::sh_quote;
    let script = format!("printf %s {} > {} && sysctl --system >/dev/null", sh_quote(sysctl_file_text()), SYSCTL_FILE);
    crate::platform::unix::run_as_admin(&script)?;
    if low_ports_allowed() {
        Ok(())
    } else {
        Err("Linux kept ports below 1024 closed. NexDB will use port 8080 instead.".into())
    }
}

/// Adds NexDB's CA to the system store (one password prompt), then, without a prompt, to the
/// browsers' own stores (Chrome's ~/.pki/nssdb and each Firefox profile) when `certutil` is there.
#[cfg(target_os = "linux")]
pub fn trust_ca(ca_pem: &Path) -> Result<String, String> {
    let installed = Path::new("/usr/local/share/ca-certificates/nexdb-local-ca.crt");
    let same = std::fs::read(installed).ok() == std::fs::read(ca_pem).ok();
    if !same {
        if let Err(e) = crate::platform::unix::run_as_admin(&system_trust_script(&ca_pem.display().to_string())) {
            return Ok(format!("Not trusted ({e}) · HTTPS sites will show a warning until you trust it"));
        }
    }
    let home = crate::platform::unix::home();
    let nssdb = home.join(".pki/nssdb");
    let mut stores = vec![nssdb.clone()];
    stores.extend(firefox_profiles(&home));
    let certutil = |db: &Path, args: &[&str]| {
        std::process::Command::new("certutil").arg("-d").arg(format!("sql:{}", db.display())).args(args).output()
    };
    if certutil(&nssdb, &["-L"]).is_err() {
        return Ok("Trusted by Linux · for Chrome and Firefox, install libnss3-tools and press Trust again".into());
    }
    if !nssdb.join("cert9.db").is_file() {
        let _ = std::fs::create_dir_all(&nssdb);
        let _ = certutil(&nssdb, &["-N", "--empty-password"]);
    }
    let pem = ca_pem.display().to_string();
    for db in &stores {
        let _ = certutil(db, &["-D", "-n", "NexDB local CA"]);
        let _ = certutil(db, &["-A", "-t", "C,,", "-n", "NexDB local CA", "-i", &pem]);
    }
    Ok("Trusted for .test and localhost sites".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysctl_file_opens_port_80_and_up() {
        assert_eq!(sysctl_file_text(), "net.ipv4.ip_unprivileged_port_start=80\n");
    }

    #[test]
    fn reads_whether_low_ports_are_open() {
        assert!(!low_ports_from("1024\n"));
        assert!(low_ports_from("80\n"));
        assert!(low_ports_from("0\n"));
        assert!(!low_ports_from("garbage"));
    }

    #[test]
    fn web_ports_fall_back_to_8080() {
        assert_eq!(web_ports(true, true), (80, 8080));
        assert_eq!(web_ports(true, false), (80, 80));
        assert_eq!(web_ports(false, true), (8080, 8081));
        assert_eq!(web_ports(false, false), (8080, 8080));
        assert_eq!(https_port(true), 443);
        assert_eq!(https_port(false), 8443);
    }

    #[test]
    fn finds_firefox_profiles_with_a_certificate_store() {
        let home = tempfile::tempdir().unwrap();
        let ff = home.path().join(".mozilla/firefox");
        for p in ["a.default", "b.empty"] {
            std::fs::create_dir_all(ff.join(p)).unwrap();
        }
        std::fs::write(ff.join("a.default/cert9.db"), "").unwrap();
        let snap = home.path().join("snap/firefox/common/.mozilla/firefox/c.snap");
        std::fs::create_dir_all(&snap).unwrap();
        std::fs::write(snap.join("cert9.db"), "").unwrap();
        assert_eq!(firefox_profiles(home.path()), vec![ff.join("a.default"), snap]);
    }

    #[test]
    fn system_trust_script_quotes_the_path() {
        let s = system_trust_script("/home/a b/ca.pem");
        assert!(s.contains("cp '/home/a b/ca.pem' /usr/local/share/ca-certificates/nexdb-local-ca.crt"));
        assert!(s.ends_with("update-ca-certificates"));
    }
}
