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

/// Folders where Ubuntu and Debian keep 64-bit libraries.
pub const SYSTEM_LIB_DIRS: [&str; 3] = ["/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu", "/usr/lib64"];

/// MySQL looks for `libaio.so.1`; Ubuntu 24.04 and newer ship it as `libaio.so.1t64`. For an
/// unpacked MySQL folder (one with `bin/mysqld`) on such a system: (the t64 file, the link to make
/// in MySQL's own `lib/private`, which mysqld searches through its RPATH). None when no link is needed.
pub fn libaio_link(dir: &Path, lib_dirs: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    if !dir.join("bin").join("mysqld").exists() || lib_dirs.iter().any(|d| d.join("libaio.so.1").exists()) {
        return None;
    }
    let from = lib_dirs.iter().map(|d| d.join("libaio.so.1t64")).find(|p| p.exists())?;
    Some((from, dir.join("lib").join("private").join("libaio.so.1")))
}

/// Makes the `libaio.so.1` link inside a freshly unpacked MySQL folder when the system needs it.
/// No password needed: the link lives in NexDB's own folder.
#[cfg(target_os = "linux")]
pub fn provide_libaio(dir: &Path) {
    let dirs: Vec<PathBuf> = SYSTEM_LIB_DIRS.iter().map(PathBuf::from).collect();
    if let Some((from, to)) = libaio_link(dir, &dirs) {
        if let Some(parent) = to.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(&to);
        let _ = std::os::unix::fs::symlink(from, to);
    }
}

/// The loader's "error while loading shared libraries: libaio.so.1: ..." as a plain message
/// with the command that fixes it (the AppImage has no package to pull these in). `None` when
/// the text isn't a missing-library error.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn missing_library_message(program: &str, text: &str) -> Option<String> {
    let after = text.split("error while loading shared libraries: ").nth(1)?;
    let lib = after.split(':').next()?.trim();
    if lib.is_empty() {
        return None;
    }
    Some(if lib.starts_with("libaio") || lib.starts_with("libnuma") {
        format!(
            "{program} needs a system library this PC doesn't have yet ({lib}). Open a terminal, run              sudo apt install libaio1t64 libnuma1 (on Ubuntu 22.04: sudo apt install libaio1 libnuma1),              then click Try again."
        )
    } else {
        format!("{program} needs a system library this PC doesn't have yet ({lib}). Install it with your package manager, then click Try again.")
    })
}

/// Where NexDB puts its certificate for the system store.
pub const SYSTEM_CA_FILE: &str = "/usr/local/share/ca-certificates/nexdb-local-ca.crt";

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The one administrator script the Linux uninstaller runs. The .deb package goes first: if apt
/// can't remove it (an update is running, say), the script stops there and NexDB still works.
/// Then the hosts file without NexDB's addresses (prepared at `hosts_tmp`), ports 80/443 back to
/// Linux's default, and NexDB's certificate out of the system store.
pub fn root_cleanup_script(hosts_tmp: &str, hosts_path: &str, deb: bool) -> String {
    let package = if deb { "apt-get -o DPkg::Lock::Timeout=60 remove -y nex-db || exit $?\n" } else { "" };
    format!(
        "{package}cp {} {}\nrm -f {SYSCTL_FILE}\nsysctl -w net.ipv4.ip_unprivileged_port_start=1024 >/dev/null 2>&1 || true\nrm -f {SYSTEM_CA_FILE}\nupdate-ca-certificates --fresh >/dev/null 2>&1 || true\n",
        quote(hosts_tmp),
        quote(hosts_path)
    )
}

/// Whether the uninstaller goes on to remove NexDB's own files: only when the administrator
/// part worked. A cancelled password prompt removes nothing.
pub fn user_cleanup_follows(root_part: &Result<(), String>) -> bool {
    root_part.is_ok()
}

/// What to say when the administrator part didn't finish: a cancelled prompt, or a package apt
/// couldn't remove (an update is running, say).
pub fn uninstall_stopped(error: &str) -> String {
    if error == crate::platform::pkexec_error(126, "") {
        return "Uninstall cancelled. Nothing was removed.".into();
    }
    format!("NexDB couldn't be removed, so it is still installed. {error} Your projects and databases are untouched. Close other programs that install or update software, then try again.")
}

/// The AppImage file this NexDB runs from. A NexDB started from another AppImage (a terminal,
/// say) inherits that program's variables, so the running program must be inside the mount.
pub fn own_appimage(appimage: Option<&str>, appdir: Option<&str>, exe: &Path) -> Option<PathBuf> {
    let appdir = appdir.filter(|d| !d.is_empty())?;
    let appimage = appimage.filter(|f| !f.is_empty())?;
    exe.starts_with(appdir).then(|| PathBuf::from(appimage))
}

/// Whether `dpkg -s nex-db` describes an installed package (one removed but with its settings
/// left behind is still listed).
pub fn deb_installed(dpkg_status: &str) -> bool {
    dpkg_status.lines().any(|l| l.trim() == "Status: install ok installed")
}

/// Takes NexDB's certificate out of Chrome's and Firefox's own stores.
#[cfg(target_os = "linux")]
pub fn untrust_browsers() {
    let home = crate::platform::unix::home();
    let mut stores = vec![home.join(".pki/nssdb")];
    stores.extend(firefox_profiles(&home));
    for db in stores.iter().filter(|d| d.join("cert9.db").is_file()) {
        let _ = std::process::Command::new("certutil").arg("-d").arg(format!("sql:{}", db.display())).args(["-D", "-n", "NexDB local CA"]).output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_script_removes_the_package_first_and_stops_if_it_fails() {
        // A busy apt must leave the .test addresses, ports and certificate as they were.
        let s = root_cleanup_script("/tmp/nexdb-hosts", "/etc/hosts", true);
        let first = s.lines().next().unwrap();
        assert!(first.starts_with("apt-get ") && first.contains("remove -y nex-db") && first.ends_with("|| exit $?"), "{first}");
        assert!(first.contains("DPkg::Lock::Timeout="), "{first}");
        assert!(s.find("apt-get").unwrap() < s.find("cp ").unwrap());
        assert!(!root_cleanup_script("/tmp/nexdb-hosts", "/etc/hosts", false).contains("apt-get"));
    }

    #[test]
    fn root_script_resets_ports_and_certificate() {
        let s = root_cleanup_script("/tmp/nexdb-hosts", "/etc/hosts", false);
        assert!(s.contains("cp '/tmp/nexdb-hosts' '/etc/hosts'"), "{s}");
        assert!(s.contains(&format!("rm -f {SYSCTL_FILE}")));
        assert!(s.contains("sysctl -w net.ipv4.ip_unprivileged_port_start=1024"));
        assert!(s.contains("rm -f /usr/local/share/ca-certificates/nexdb-local-ca.crt"));
        assert!(s.contains("update-ca-certificates --fresh"));
    }

    #[test]
    fn only_nexdbs_own_appimage_is_deleted() {
        let image = own_appimage(Some("/home/u/NexDB.AppImage"), Some("/tmp/.mount_NexDB1"), Path::new("/tmp/.mount_NexDB1/usr/bin/nexdb"));
        assert_eq!(image, Some(PathBuf::from("/home/u/NexDB.AppImage")));
        // Started from another AppImage's terminal: the variables are that program's, not NexDB's.
        assert_eq!(own_appimage(Some("/home/u/Term.AppImage"), Some("/tmp/.mount_Term1"), Path::new("/usr/bin/nexdb")), None);
        assert_eq!(own_appimage(Some("/home/u/NexDB.AppImage"), None, Path::new("/usr/bin/nexdb")), None);
        assert_eq!(own_appimage(Some("/home/u/NexDB.AppImage"), Some(""), Path::new("/usr/bin/nexdb")), None);
        assert_eq!(own_appimage(None, None, Path::new("/usr/bin/nexdb")), None);
    }

    #[test]
    fn a_failed_admin_part_is_not_called_a_cancel() {
        let cancelled = uninstall_stopped(&crate::platform::pkexec_error(126, ""));
        assert_eq!(cancelled, "Uninstall cancelled. Nothing was removed.");
        let failed = uninstall_stopped(&crate::platform::pkexec_error(100, "E: Could not get lock"));
        assert!(failed.contains("Could not get lock") && !failed.contains("cancelled"), "{failed}");
        assert!(failed.contains("still installed") && failed.contains("again"), "{failed}");
    }

    #[test]
    fn a_removed_package_does_not_count_as_installed() {
        assert!(deb_installed("Package: nex-db\nStatus: install ok installed\n"));
        assert!(!deb_installed("Package: nex-db\nStatus: deinstall ok config-files\n"));
        assert!(!deb_installed(""));
    }

    #[test]
    fn cancelled_password_prompt_skips_user_cleanup() {
        assert!(!user_cleanup_follows(&Err("cancelled".into())));
        assert!(user_cleanup_follows(&Ok(())));
    }

    #[test]
    fn a_missing_system_library_becomes_an_apt_command() {
        let raw = "/home/u/NexDB/bin/mysql/mysql-8.4.9/bin/mysqld: error while loading shared libraries: libaio.so.1: cannot open shared object file: No such file or directory";
        let m = missing_library_message("MySQL", raw).unwrap();
        assert!(m.contains("libaio.so.1"), "{m}");
        assert!(m.contains("sudo apt install libaio1t64 libnuma1"), "{m}");
        assert!(!m.contains("/home/u/NexDB"), "no raw loader text: {m}");
        let numa = missing_library_message("MySQL", "mysqld: error while loading shared libraries: libnuma.so.1: cannot open shared object file").unwrap();
        assert!(numa.contains("sudo apt install libaio1t64 libnuma1"), "{numa}");
        // Any other library: named, with no made-up package.
        let other = missing_library_message("MySQL", "mysqld: error while loading shared libraries: libfoo.so.3: cannot open shared object file").unwrap();
        assert!(other.contains("libfoo.so.3") && !other.contains("apt install"), "{other}");
        assert!(missing_library_message("MySQL", "[ERROR] Can't create data directory").is_none());
    }

    fn mysql_folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        std::fs::write(dir.path().join("bin/mysqld"), b"").unwrap();
        dir
    }

    #[test]
    fn mysql_gets_libaio_from_the_t64_file_when_the_old_name_is_missing() {
        let mysql = mysql_folder();
        let sys = tempfile::tempdir().unwrap();
        std::fs::write(sys.path().join("libaio.so.1t64"), b"").unwrap();
        let (from, to) = libaio_link(mysql.path(), &[sys.path().to_path_buf()]).unwrap();
        assert_eq!(from, sys.path().join("libaio.so.1t64"));
        assert_eq!(to, mysql.path().join("lib/private/libaio.so.1"));
    }

    #[test]
    fn no_libaio_link_when_the_system_has_the_old_name_or_it_is_not_mysql() {
        let mysql = mysql_folder();
        let sys = tempfile::tempdir().unwrap();
        std::fs::write(sys.path().join("libaio.so.1t64"), b"").unwrap();
        std::fs::write(sys.path().join("libaio.so.1"), b"").unwrap();
        assert_eq!(libaio_link(mysql.path(), &[sys.path().to_path_buf()]), None);
        let apache = tempfile::tempdir().unwrap();
        assert_eq!(libaio_link(apache.path(), &[sys.path().to_path_buf()]), None);
    }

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
