//! What happens to the NexDB folder when NexDB is uninstalled. The uninstaller runs
//! `NexDB.exe --uninstall` first; this asks whether to keep the folder (the default) or delete it.

use std::path::{Path, PathBuf};

use crate::settings;

/// What the folder holds, for the question.
pub struct Contents {
    pub root: PathBuf,
    pub www: PathBuf,
    pub projects: usize,
    pub databases: usize,
}

/// The NexDB folder to ask about: only one with NexDB's own settings in it, so a damaged
/// pointer can never point the delete at some other folder.
pub fn find(config_dir: Option<&Path>) -> Option<Contents> {
    let (root, s) = settings::locate(config_dir)?;
    let www = PathBuf::from(&s.www_dir);
    let count_dirs = |dir: &Path| {
        std::fs::read_dir(dir)
            .map(|it| it.flatten().filter(|e| e.path().is_dir()).count())
            .unwrap_or(0)
    };
    let projects = count_dirs(&www);
    // Each MySQL/PostgreSQL data folder holds one folder per database, plus the built-in ones.
    let builtin = ["mysql", "performance_schema", "sys", "#innodb_temp", "#innodb_redo", "base", "global", "pg_wal"];
    let databases = std::fs::read_dir(root.join("data"))
        .map(|servers| {
            servers
                .flatten()
                .filter(|s| s.path().is_dir())
                .map(|s| {
                    std::fs::read_dir(s.path())
                        .map(|it| {
                            it.flatten()
                                .filter(|e| e.path().is_dir())
                                .filter(|e| !builtin.contains(&e.file_name().to_string_lossy().as_ref()))
                                .filter(|e| !e.file_name().to_string_lossy().starts_with("pg_"))
                                .count()
                        })
                        .unwrap_or(0)
                })
                .sum()
        })
        .unwrap_or(0);
    Some(Contents { root, www, projects, databases })
}

/// The question, in plain words. Keeping is the default answer.
pub fn question(c: &Contents) -> String {
    let inside = c.www.starts_with(&c.root);
    let mut text = format!(
        "Also delete the NexDB folder?\n\n{}\n\nIt holds {} and the PHP, MySQL and other versions NexDB installed.",
        c.root.display(),
        if inside {
            format!("your {} and {}", plural(c.projects, "project"), plural(c.databases, "database"))
        } else {
            format!("your {}", plural(c.databases, "database"))
        }
    );
    if !inside {
        text.push_str(&format!("\nYour projects in {} stay either way.", c.www.display()));
    }
    text.push_str(
        "\n\nNo (recommended): keep it. Install NexDB again and everything is still there.\nYes: delete it now. This can't be undone.",
    );
    text
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}

/// Whether deleting `target` would take the home folder with it (setup accepts any folder).
fn too_broad(target: &Path, home: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let target = real(target);
    target.parent().is_none() || real(home).starts_with(&target)
}

/// What NexDB itself writes in its app-data folder.
#[cfg_attr(windows, allow(dead_code))]
const RECORDS: [&str; 3] = [".nexdb-lic", "probe", "hosts.new"];

/// Removes NexDB's own records in `dir`, but never anything in `keep`: people can set the NexDB
/// folder, projects or databases up inside it.
#[cfg_attr(windows, allow(dead_code))]
fn remove_records(dir: &Path, keep: &[PathBuf]) {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let keep: Vec<PathBuf> = keep.iter().map(|k| real(k)).collect();
    let here = real(dir);
    if keep.iter().any(|k| here.starts_with(k)) {
        for name in RECORDS {
            remove_any(&here.join(name));
        }
    } else {
        remove_except(&here, &keep);
    }
}

#[cfg_attr(windows, allow(dead_code))]
fn remove_except(path: &Path, keep: &[PathBuf]) {
    if keep.iter().any(|k| k == path) {
        return;
    }
    if !keep.iter().any(|k| k.starts_with(path)) {
        return remove_any(path);
    }
    for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
        remove_except(&entry.path(), keep);
    }
}

/// Removes a file, a link (not what it points to) or a folder.
#[cfg_attr(windows, allow(dead_code))]
fn remove_any(path: &Path) {
    let _ = match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(_) => Ok(()),
    };
}

/// The folders an uninstall leaves alone: all of the user's when the NexDB folder is kept,
/// otherwise the projects and databases outside it.
#[cfg(unix)]
fn kept_folders(config_dir: Option<&Path>, delete_folder: bool) -> Vec<PathBuf> {
    let Some((root, s)) = settings::locate(config_dir) else { return Vec::new() };
    let mut keep = vec![PathBuf::from(&s.www_dir)];
    keep.extend(s.mysql.and_then(|m| m.data_dir).map(PathBuf::from));
    if delete_folder {
        keep.retain(|k| !k.starts_with(&root));
    } else {
        keep.push(root);
    }
    keep
}

/// Deletes the folder. Files still in use are left; the message says where.
pub fn delete(root: &Path) -> Result<(), String> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if home.is_some_and(|h| too_broad(root, &h)) {
        return Err(format!("{} holds your whole home folder, so NexDB didn't delete it. Delete what you don't need yourself.", root.display()));
    }
    std::fs::remove_dir_all(root).map_err(|e| {
        format!("Some files in {} couldn't be deleted ({e}). Delete the folder yourself once nothing uses it.", root.display())
    })
}

/// macOS has no uninstaller, so NexDB undoes what it added to the Mac itself (Settings →
/// Updates → Uninstall NexDB). Servers must be stopped first. Returns what couldn't be done,
/// in plain words; an empty list means everything went.
#[cfg(target_os = "macos")]
pub fn remove_from_mac(config_dir: Option<&Path>, delete_folder: bool) -> Vec<String> {
    let mut problems = Vec::new();
    let mut note = |r: Result<(), String>, what: &str| {
        if let Err(e) = r {
            problems.push(format!("{what}: {e}"));
        }
    };
    let found = find(config_dir);
    let keep = kept_folders(config_dir, delete_folder);
    // Services NexDB left running (Settings has already stopped its own).
    if let Some((root, s)) = settings::locate(config_dir) {
        crate::supervisor::stop_saved(&root, &s);
    }

    // Open at login.
    note(crate::tray::autostart_set(false), "Open at login");
    // The .test addresses in /etc/hosts (macOS asks for the password, as when they were added).
    note(crate::projects::sync_hosts_elevated(&[]), "The .test addresses in /etc/hosts");
    // NexDB's HTTPS certificate in the login keychain.
    if let Ok(ca) = crate::admin::ensure_ca_existing(&crate::admin::ca_dir()) {
        let keychain = crate::platform::unix::home().join("Library/Keychains/login.keychain-db");
        let _ = std::process::Command::new("/usr/bin/security")
            .args(["delete-certificate", "-t", "-Z", &ca.thumbprint])
            .arg(&keychain)
            .output();
    }
    // The PHP picked for other terminals (~/.zprofile block and its scripts).
    if let Some(c) = &found {
        note(crate::syspath::choose_none(&c.root), "The PHP for other terminals");
    }
    // The license key in the Keychain, and NexDB's own records.
    let _ = std::process::Command::new("/usr/bin/security")
        .args(["delete-generic-password", "-s", "com.jamrsx.nexdb", "-a", "nexdb-license-key"])
        .output();
    remove_records(&crate::platform::local_data_dir().join("NexDB"), &keep);
    // The shortcuts NexDB made (only if they are still shortcuts) and its uninstaller file.
    let mut made = vec![crate::platform::unix::home().join("Desktop").join("NexDB.app")];
    if let Some(c) = &found {
        made.push(c.root.join("NexDB.app"));
        let _ = std::fs::remove_file(c.root.join("Uninstall NexDB.command"));
        let _ = std::fs::remove_file(c.root.join("etc").join(".mac-shortcuts"));
    }
    for link in made {
        if std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()) {
            let _ = std::fs::remove_file(&link);
        }
    }
    // The NexDB folder, when asked; projects outside it always stay.
    if delete_folder {
        if let Some(c) = &found {
            note(delete(&c.root), "The NexDB folder");
        }
    }
    // Last: the pointer to the NexDB folder and the app's settings.
    if let Some(dir) = config_dir {
        remove_records(dir, &keep);
    }
    problems
}

/// Linux: Settings → Updates → Uninstall NexDB. One password prompt covers
/// everything that needs an administrator; if that part doesn't finish, nothing is stopped or
/// removed and the error says so. `stop` stops the servers and anything else NexDB runs, once
/// that part is done. Returns what couldn't be done.
#[cfg(target_os = "linux")]
pub fn remove_from_linux(config_dir: Option<&Path>, delete_folder: bool, stop: impl FnOnce()) -> Result<Vec<String>, String> {
    use crate::linuxadmin;
    let found = find(config_dir);
    let keep = kept_folders(config_dir, delete_folder);
    let data = crate::platform::local_data_dir().join("NexDB");
    let var = |name: &str| std::env::var(name).ok();
    let exe = std::env::current_exe().unwrap_or_default();
    let appimage = linuxadmin::own_appimage(var("APPIMAGE").as_deref(), var("APPDIR").as_deref(), &exe);
    let deb = appimage.is_none()
        && std::process::Command::new("dpkg")
            .args(["-s", "nex-db"])
            .env("LC_ALL", "C")
            .output()
            .is_ok_and(|o| linuxadmin::deb_installed(&String::from_utf8_lossy(&o.stdout)));

    // The administrator part. An unreadable hosts file stops here: it must never be replaced
    // by an empty one.
    let hosts_path = crate::projects::hosts_path();
    let hosts = std::fs::read_to_string(&hosts_path).map_err(|e| format!("Couldn't read {}: {e}. Nothing was removed.", hosts_path.display()))?;
    let cleaned = crate::projects::apply_block(&hosts, &[]);
    let ours = |p: &str| Path::new(p).exists();
    if deb || cleaned.trim_end() != hosts.trim_end() || ours(linuxadmin::SYSCTL_FILE) || ours(linuxadmin::SYSTEM_CA_FILE) {
        // In the user's own folder, not /tmp, so no other account can swap it before it is copied.
        std::fs::create_dir_all(&data).map_err(|e| format!("Couldn't prepare the uninstall: {e}. Nothing was removed."))?;
        let tmp = data.join("hosts.new");
        std::fs::write(&tmp, &cleaned).map_err(|e| format!("Couldn't prepare the uninstall: {e}. Nothing was removed."))?;
        let script = linuxadmin::root_cleanup_script(&tmp.display().to_string(), &hosts_path.display().to_string(), deb);
        let root_part = crate::platform::unix::run_as_admin(&script);
        let _ = std::fs::remove_file(&tmp);
        if !linuxadmin::user_cleanup_follows(&root_part) {
            return Err(linuxadmin::uninstall_stopped(&root_part.unwrap_err()));
        }
    }

    let mut problems = Vec::new();
    let mut note = |r: Result<(), String>, what: &str| {
        if let Err(e) = r {
            problems.push(format!("{what}: {e}"));
        }
    };
    stop();
    // Services NexDB left running earlier.
    if let Some((root, s)) = settings::locate(config_dir) {
        crate::supervisor::stop_saved(&root, &s);
    }
    let hosts_left = std::fs::read_to_string(&hosts_path).is_ok_and(|now| crate::projects::apply_block(&now, &[]).trim_end() != now.trim_end());
    if hosts_left {
        note(Err(format!("they couldn't be taken out. Open {} as an administrator and delete NexDB's lines.", hosts_path.display())), "The .test addresses");
    }
    note(crate::tray::autostart_set(false), "Open at login");
    linuxadmin::untrust_browsers();
    let _ = std::fs::remove_dir_all(crate::admin::ca_dir());
    if let Some(c) = &found {
        note(crate::syspath::choose_none(&c.root), "The PHP for other terminals");
    }
    note(crate::license::dpapi::forget_key(), "The license key in the keyring");
    remove_records(&data, &keep);
    if let Some(file) = appimage {
        note(std::fs::remove_file(&file).map_err(|e| format!("{e}. Delete {} yourself.", file.display())), "The AppImage file");
    }
    // The NexDB folder, when asked; projects outside it always stay.
    if delete_folder {
        if let Some(c) = &found {
            note(delete(&c.root), "The NexDB folder");
        }
    }
    // Last: the pointer to the NexDB folder and the app's settings.
    if let Some(dir) = config_dir {
        remove_records(dir, &keep);
    }
    Ok(problems)
}

/// macOS: `NexDB --uninstall`, run by `Uninstall NexDB.command` in the NexDB folder. Asks with
/// macOS dialogs (keeping the folder is the default), then does what Settings → Updates →
/// Uninstall NexDB does.
#[cfg(target_os = "macos")]
pub fn run_mac(config_dir: Option<&Path>) {
    let q = crate::platform::applescript_quote;
    let found = find(config_dir);
    let text = match &found {
        Some(c) => format!(
            "Uninstall NexDB from this Mac?\n\nNexDB removes what it added to the Mac (Open at login, the .test addresses, its certificate and settings) and moves NexDB.app to the Trash.\n\nThe NexDB folder {} holds {}.",
            c.root.display(),
            if c.www.starts_with(&c.root) {
                format!("your {} and {}", plural(c.projects, "project"), plural(c.databases, "database"))
            } else {
                format!("your {}", plural(c.databases, "database"))
            }
        ),
        None => "Uninstall NexDB from this Mac?".into(),
    };
    let buttons = if found.is_some() {
        "{\"Cancel\", \"Uninstall, delete the folder\", \"Uninstall, keep the folder\"}"
    } else {
        "{\"Cancel\", \"Uninstall, keep the folder\"}"
    };
    let answer = dialog(&format!(
        "button returned of (display dialog {} with title \"Uninstall NexDB\" buttons {buttons} default button \"Uninstall, keep the folder\" cancel button \"Cancel\" with icon caution)",
        q(&text)
    ));
    let Some(answer) = answer else { return };
    let delete_folder = answer.contains("delete");
    if delete_folder {
        let root = found.as_ref().map(|c| c.root.display().to_string()).unwrap_or_default();
        let sure = dialog(&format!(
            "button returned of (display dialog {} with title \"Delete the NexDB folder\" buttons {{\"Keep it\", \"Delete it\"}} default button \"Keep it\" cancel button \"Keep it\" with icon stop)",
            q(&format!("Delete {root} and everything in it?\n\nThis can't be undone."))
        ));
        if sure.as_deref() != Some("Delete it") {
            return;
        }
    }
    let mut problems = remove_from_mac(config_dir, delete_folder);
    if let Err(e) = trash_app() {
        problems.push(e);
    }
    let done = if problems.is_empty() {
        "NexDB is uninstalled.".to_string()
    } else {
        format!("NexDB is uninstalled, except for these; you can do them by hand:\n\n{}", problems.join("\n"))
    };
    let _ = dialog(&format!("display dialog {} with title \"Uninstall NexDB\" buttons {{\"OK\"}} default button \"OK\"", q(&done)));
}

/// One AppleScript dialog; None when cancelled.
#[cfg(target_os = "macos")]
fn dialog(script: &str) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/osascript").args(["-e", script]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// macOS: moves NexDB.app (the bundle this program runs from) to the Trash through Finder.
#[cfg(target_os = "macos")]
pub fn trash_app() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or("NexDB isn't running from an .app, so there's nothing to move to the Trash.")?;
    let script = format!(
        "tell application \"Finder\" to delete (POSIX file {} as alias)",
        crate::platform::applescript_quote(&app.display().to_string())
    );
    let out = std::process::Command::new("/usr/bin/osascript").args(["-e", &script]).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("Drag {} to the Trash yourself.", app.display()))
    }
}

/// Runs the whole thing with Windows message boxes. Returns when the user has answered.
#[cfg(windows)]
pub fn run(config_dir: Option<&Path>) {
    // Services keep running after NexDB quits; without NexDB nothing could stop them.
    if let Some((root, s)) = settings::locate(config_dir) {
        crate::supervisor::stop_saved(&root, &s);
    }
    let Some(c) = find(config_dir) else { return };
    if !ask(&question(&c), "Uninstall NexDB", true) {
        return;
    }
    let sure = format!(
        "Delete {} and everything in it?\n\nThis can't be undone.",
        c.root.display()
    );
    if !ask(&sure, "Delete the NexDB folder", true) {
        return;
    }
    if let Err(e) = delete(&c.root) {
        tell(&e, "Uninstall NexDB");
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Yes/No, with No as the default button. True means Yes.
#[cfg(windows)]
fn ask(text: &str, title: &str, warn: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO,
    };
    let icon = if warn { MB_ICONWARNING } else { MB_ICONQUESTION };
    let (t, c) = (wide(text), wide(title));
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_DEFBUTTON2 | icon | MB_SETFOREGROUND) == IDYES }
}

#[cfg(windows)]
fn tell(text: &str, title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND};
    let (t, c) = (wide(text), wide(title));
    unsafe {
        MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_install(dir: &Path) {
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        let www = dir.join("www");
        std::fs::write(
            dir.join("etc").join("devmanager.json"),
            serde_json::json!({
                "www_dir": www, "php_fastcgi_port": 9085, "apache_port": null, "nginx_port": null,
                "components": [], "mysql": null
            })
            .to_string(),
        )
        .unwrap();
        for p in ["shop", "blog"] {
            std::fs::create_dir_all(www.join(p)).unwrap();
        }
        for d in ["mysql", "sys", "shop", "blog", "crm"] {
            std::fs::create_dir_all(dir.join("data").join("mysql-9.7").join(d)).unwrap();
        }
    }

    #[test]
    fn asks_only_about_a_real_nexdb_folder() {
        let dir = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        // No pointer and no settings: nothing to ask, nothing deleted.
        std::fs::create_dir_all(dir.path().join("www")).unwrap();
        settings::write_pointer(config.path(), dir.path()).unwrap();
        let found = find(Some(config.path()));
        assert!(found.is_none() || found.unwrap().root != dir.path());
    }

    #[test]
    fn counts_projects_and_databases_and_keeps_by_default_wording() {
        let dir = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        fake_install(dir.path());
        settings::write_pointer(config.path(), dir.path()).unwrap();
        let c = find(Some(config.path())).expect("a NexDB folder");
        assert_eq!(c.root, dir.path());
        assert_eq!(c.projects, 2);
        assert_eq!(c.databases, 3);
        let q = question(&c);
        assert!(q.contains("2 projects and 3 databases"), "{q}");
        assert!(q.contains("No (recommended): keep it"), "{q}");
    }

    #[test]
    fn delete_removes_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("NexDB");
        fake_install(&root);
        delete(&root).unwrap();
        assert!(!root.exists());
    }

    #[test]
    fn records_go_but_a_kept_nexdb_folder_stays() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("NexDB");
        std::fs::create_dir_all(data.join("probe")).unwrap();
        std::fs::write(data.join(".nexdb-lic"), b"x").unwrap();
        std::fs::create_dir_all(data.join("stack/www/shop")).unwrap();
        std::fs::create_dir_all(data.join("stack/data")).unwrap();
        // The NexDB folder was set up inside the app-data folder.
        remove_records(&data, &[data.join("stack")]);
        assert!(data.join("stack/www/shop").is_dir() && data.join("stack/data").is_dir());
        assert!(!data.join("probe").exists() && !data.join(".nexdb-lic").exists());
        // The app-data folder is the NexDB folder.
        std::fs::create_dir_all(data.join("probe")).unwrap();
        std::fs::write(data.join(".nexdb-lic"), b"x").unwrap();
        remove_records(&data, &[data.clone()]);
        assert!(data.join("stack/www/shop").is_dir());
        assert!(!data.join("probe").exists() && !data.join(".nexdb-lic").exists());
        // Nothing to keep in it: all of it goes.
        remove_records(&data, &[dir.path().join("elsewhere")]);
        assert!(!data.exists());
    }

    #[test]
    fn the_home_folder_and_above_are_never_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home/ann");
        std::fs::create_dir_all(home.join("NexDB")).unwrap();
        assert!(too_broad(&home, &home));
        assert!(too_broad(&dir.path().join("home"), &home));
        assert!(too_broad(Path::new("/"), &home));
        assert!(!too_broad(&home.join("NexDB"), &home));
    }
}
