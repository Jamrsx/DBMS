# NexDB for Linux (Stages 1–2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A `.deb` and AppImage of NexDB that install on Ubuntu 22.04+ and run the core flow (setup, Apache + PHP + MySQL, `myshop.test` on port 80, phpMyAdmin, terminals) with NexDB's own Linux servers — ready for the user's first test on Ubuntu 26.04.

**Architecture:** Linux joins the Mac pattern: `platform.rs` gains a Linux side, today's `not(windows)` code that is really macOS-only is narrowed to `target_os = "macos"` with a Linux branch beside it, the catalog gains a `linux` block per line, and Linux server builds come from `Jamrsx/nexdb-servers` plus official Linux downloads. All Linux code is verified on GitHub `ubuntu-22.04` runners (this PC is Windows).

**Tech Stack:** Rust (Tauri 2), React/TS, GitHub Actions `ubuntu-22.04`, bash build scripts, Python catalog tool, `keyring` crate (Secret Service), `trash` crate.

**Spec:** `docs/superpowers/specs/2026-12-04-nexdb-linux-design.md`

Out of this plan (next plan, after the user's test): Stage 4 fix rounds, Stage 5 gaps (Nex tour, full wording pass, system scan of apt/LAMPP installs, uninstall), Stage 6 release + website.

## Global Constraints

- Version: Linux ships first as **0.6.4**, same number on Windows, Mac and Linux; every later update ships to all three together.
- Floor: Ubuntu 22.04 (glibc 2.35), x86_64 only. Everything we build is built on `ubuntu-22.04`.
- Officially supported: Ubuntu 22.04+, Linux Mint 21+, Pop!_OS 22.04+, Debian 12. No Fedora-specific code.
- Windows and Mac behaviour must not change: every Windows/Mac test stays green; Mac-only code moves to `#[cfg(target_os = "macos")]`, never deleted.
- Own servers only; never `apt install` a server. MariaDB and Memcached: no Linux download.
- Ports 80/443 through one `pkexec` prompt writing `/etc/sysctl.d/60-nexdb-ports.conf` = `net.ipv4.ip_unprivileged_port_start=80`; cancel → 8080/8443 with a plain message.
- License: Secret Service key; without one, key = SHA-256 of `"nexdb-license-v1:" + /etc/machine-id`.
- Plain-language messages (Nielsen heuristics); no raw command output unless asked.
- Every built server checks its own `--version` against the label (anti-goal: mislabelled versions).
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Pushes go to `linux-port` only (and `main` of `Jamrsx/nexdb-servers` for Task 1).

## Review Focus

1. **The user cancels a `pkexec` prompt** (ports, hosts, certificate): nothing half-changed, a plain sentence, the app keeps working. Tests in Tasks 4 and 6.
2. **A server download on a bare Ubuntu 22.04 misses a shared library** (`libaio`, `libncurses`, `libnuma`): must be caught before the user sees it. Smoke check in Task 3.
3. **Paths in the UI on Linux:** `isMac` is false on Linux, so the frontend would use `\` and `C:\` examples. Test in Task 9.
4. **No tray area** (GNOME without AppIndicator): closing the window must not leave NexDB unreachable. Test in Task 9.
5. **Keyring locked or missing:** activation still works via the file fallback, and an existing license stays readable after the keyring appears later. Test in Task 7.

---

### Task 0: Linux CI check workflow

**Files:**
- Create: `.github/workflows/linux-check.yml`

- [ ] **Step 1:** Write the workflow: `on: push: branches: [linux-port]` and `workflow_dispatch`; `runs-on: ubuntu-22.04`; apt install `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev patchelf`; Node 22 + `npm ci` + `npm run build` in `app/`; `cargo test --manifest-path app/src-tauri/Cargo.toml` with `RUST_BACKTRACE=1`. Print failing test names as `::error::` annotations, as `macos-check.yml` does.
- [ ] **Step 2:** Commit and push `linux-port`. Expected: the run exists. It may fail on Linux compile errors; record them — Tasks 2–9 fix them.
- [ ] **Step 3:** Commit message: `ci: Linux check on ubuntu-22.04`.

### Task 1: Linux server builds (`Jamrsx/nexdb-servers`, local clone `C:\Users\PC\Documents\nexdb-servers`)

**Files:**
- Create: `scripts/linux/build.sh`, `scripts/linux/common.sh`, `.github/workflows/linux.yml`
- Read for reference: `scripts/build.sh`, `scripts/common.sh` (Mac)

**Interfaces:**
- Produces: release `linux-servers-<YYYYMMDD-HHMM>` with assets `<id>-<version>-linux-x86_64.tar.xz` and `<id>-<version>-linux-x86_64.tar.xz.sha256`, ids `apache nginx php postgres redis`, versions from `versions.txt`. Archive layout identical to the Mac archives (same `bin/`, `conf/`, … under the top folder) so NexDB's install code is shared.

- [ ] **Step 1:** `common.sh`: `fetch`, `unpack`, `package` as on Mac; `relocate <dir>` sets `RPATH=$ORIGIN/../lib` with `patchelf` on every ELF; `check_glibc <dir>` fails if any ELF needs a `GLIBC_` symbol newer than `2.35` (`objdump -T | grep -o 'GLIBC_[0-9.]*' | sort -V | tail -1`); `check_version <bin> <expected>` fails unless the program's version output contains `<expected>`.
- [ ] **Step 2:** `build.sh <id> <version>`: Apache (with bundled APR/APR-util, OpenSSL, PCRE2), nginx (with OpenSSL, PCRE2, zlib), PHP via static-php-cli with the Mac extension list and `--ignore-cache-sources=php-src`, PostgreSQL (`--with-openssl --without-icu --without-readline`), Redis (`BUILD_TLS=yes MALLOC=libc`). Each ends with `relocate`, `check_glibc`, `check_version`, `package`.
- [ ] **Step 3:** `linux.yml` "Build Linux servers": `runs-on: ubuntu-22.04`, matrix from `versions.txt` (excluding `mysql node mailpit`), uploads, a final job publishing the release.
- [ ] **Step 4:** Push, run the workflow. Expected: green, release with one archive + `.sha256` per id/version.
- [ ] **Step 5:** Commit: `Linux servers: build on ubuntu-22.04, check glibc 2.35 and versions`.

### Task 2: Catalog `linux` block

**Files:**
- Modify: `app/src-tauri/src/catalog.rs` (beside `MacDownloads`, `for_this_os`)
- Create: `scripts/linux-servers/catalog.py`
- Modify: `catalog/catalog.json`

**Interfaces:**
- Produces: `pub struct LinuxDownloads { pub x86_64: Option<Download> }` with `pub fn for_this_chip(&self) -> Option<Download>`; field `#[serde(default, skip_serializing_if = "Option::is_none")] pub linux: Option<LinuxDownloads>` on the line struct and on `Tool`.
- `catalog.py release <repo> <tag>` (Task 1 builds) and `catalog.py official` (MySQL `linux-glibc2.28-x86_64.tar.xz`, Node `linux-x64.tar.xz`, MongoDB `ubuntu2204`, Mailpit and cloudflared `linux-amd64`, Python `x86_64-unknown-linux-gnu` install_only): writes `linux.x86_64` with url, size, sha256 (from the vendor's checksum file; download and hash when none is published).

- [ ] **Step 1: Failing tests** in `catalog.rs`:
```rust
#[test]
fn linux_block_is_read_and_picked_on_linux() {
    let line: Line = serde_json::from_str(r#"{ ...one line with "linux": {"x86_64": {"url":"https://x/php-8.5.13-linux-x86_64.tar.xz", ...}} }"#).unwrap();
    assert_eq!(line.linux.unwrap().for_this_chip().unwrap().url, "https://x/php-8.5.13-linux-x86_64.tar.xz");
}
#[cfg(target_os = "linux")]
#[test]
fn on_linux_lines_without_a_linux_build_have_no_download() { /* mariadb line, macos only → download None */ }
#[cfg(target_os = "macos")]
#[test]
fn on_mac_the_linux_block_is_ignored() { /* line with linux only → download None */ }
```
- [ ] **Step 2:** Push; expect FAIL in `linux-check` (types missing).
- [ ] **Step 3:** Implement: `for_this_os` takes `macos` on macOS and `linux` on Linux; Windows unchanged.
- [ ] **Step 4:** Run `catalog.py release Jamrsx/nexdb-servers <tag>` and `catalog.py official`; `catalog.json` gains `linux` blocks for apache, nginx, php, mysql, node, postgres, redis, mailpit, mongodb, python, cloudflared. Windows and `macos` entries byte-identical (check with `git diff --stat` + a Python diff of non-linux keys).
- [ ] **Step 5:** `cargo test` on Windows (unchanged tests pass) and `linux-check` green for these tests. Commit: `feat(linux): catalog linux block and Linux server downloads`.

### Task 3: Bare Ubuntu 22.04 smoke check of every Linux download

**Files:**
- Create: `scripts/linux-servers/smoke.sh`, `.github/workflows/linux-servers-check.yml`

- [ ] **Step 1:** `smoke.sh` reads `catalog/catalog.json`, downloads each `linux.x86_64`, checks sha256, unpacks, runs the main program's version command (`httpd -v`, `nginx -v`, `php -v`, `mysqld --version`, `node -v`, `postgres --version`, `redis-server --version`, `mailpit version`, `mongod --version`, `python3 --version`, `cloudflared --version`) and checks the catalog version appears in the output. Prints `ldd` "not found" lines on failure.
- [ ] **Step 2:** Workflow runs it in container `ubuntu:22.04` with only `ca-certificates curl xz-utils python3` installed. Expected: green. Any missing library (MySQL: `libaio1`, `libnuma1`, `libncurses6`) is fixed by adding it to the `.deb` `depends` list (Task 10) and to the smoke container, never silently.
- [ ] **Step 3:** Commit: `ci(linux): smoke-test every Linux server download on bare 22.04`.

### Task 4: `platform.rs` Linux side

**Files:**
- Modify: `app/src-tauri/src/platform.rs`

**Interfaces (all in `platform`, Linux behaviour; Mac unchanged):**
- `pub fn parse_ss_listen(text: &str) -> Vec<(u16, u32)>` — parses `ss -ltnpH` lines.
- `unix::listening_ports()` → `ss -ltnpH` on Linux, `lsof` on macOS.
- `unix::process_name(pid)` → `/proc/<pid>/comm`; `unix::process_path(pid)` → `read_link("/proc/<pid>/exe")`.
- `unix::run_as_admin(script: &str) -> Result<(), String>` → `pkexec /bin/sh -c <script>`; exit 126 or 127 → `"The change needs your password. It was cancelled, so nothing changed."`.
- `unix::machine_id()` → `/etc/machine-id` trimmed; `unix::device_name()` → `/etc/hostname` trimmed.
- `unix::user_shell()` fallback `/bin/bash` on Linux (`/bin/zsh` stays on macOS).
- `unix::allow_downloaded(dir)` → no-op on Linux.
- `local_data_dir()` → `$XDG_DATA_HOME` else `~/.local/share` on Linux (LOCALAPPDATA override kept).
- `COMPUTER` stays `"PC"` on Linux.

- [ ] **Step 1: Failing tests:**
```rust
#[test]
fn reads_ss_listeners() {
    let text = "LISTEN 0 511 0.0.0.0:80 0.0.0.0:* users:((\"httpd\",pid=101,fd=4))\n\
                LISTEN 0 70 127.0.0.1:3306 0.0.0.0:* users:((\"mysqld\",pid=202,fd=21))\n\
                LISTEN 0 4096 [::1]:5173 [::]:*\n";
    assert_eq!(parse_ss_listen(text), vec![(80, 101), (3306, 202)]);
}
#[cfg(target_os = "linux")]
#[test]
fn linux_data_dir_follows_xdg() { /* XDG_DATA_HOME=/tmp/x, LOCALAPPDATA unset → /tmp/x */ }
#[cfg(target_os = "linux")]
#[test]
fn linux_reads_own_process_name() { assert_eq!(unix::process_name(std::process::id()).is_some(), true); }
```
(A port held by another user's process has no `users:` part: it is left out, and the UI says "another program".)
- [ ] **Step 2:** Push; FAIL in `linux-check`.
- [ ] **Step 3:** Implement with `#[cfg(target_os = "linux")]` / `#[cfg(target_os = "macos")]` inside `unix`.
- [ ] **Step 4:** `linux-check` green for these; Windows `cargo test` green. Commit: `feat(linux): platform helpers (ss, /proc, pkexec, XDG)`.

### Task 5: Narrow Mac-only code; Linux branches compile

**Files (each `cfg(not(windows))` site that calls osascript, `/usr/bin/security`, `~/Library`, `.zprofile`, `xcode-select`, `open -a`, Finder):**
- Modify: `scan.rs`, `importer.rs`, `uninstall.rs`, `terminal.rs`, `macapp.rs` (module include → macOS only), `tray.rs`, `recyclebin.rs`, `installer.rs`, `supervisor.rs`, `fixedlink.rs`, `editors.rs`, `projects.rs`, `projectops.rs`, `migrate.rs`, `localversions.rs`, `custom.rs`, `glass.rs`, `lib.rs`, `share.rs`

- [ ] **Step 1:** For each site: wrap the Mac body in `#[cfg(target_os = "macos")]`; add a `#[cfg(target_os = "linux")]` body that does the Linux equivalent where this plan has a task for it (it calls that task's function) or, until then, returns a plain `Err("Not available on Linux yet.")` / empty result. List of the stubs left goes in the commit message.
- [ ] **Step 2:** Linux equivalents done here (small, no own task): `/etc/hosts` edit via `unix::run_as_admin`, no cache flush (`projects.rs`); open folder/file with `xdg-open`; editors via `code`/`phpstorm`/`webstorm` on PATH; `importer.rs` Mac import sources → none on Linux; `glass.rs` reports Glass look unsupported on Linux.
- [ ] **Step 3:** Push. Expected: `linux-check` compiles and all tests run (failures only in tests later tasks own). Mac check (`macos-check.yml`, dispatch it on `linux-port`) green — proves Mac unchanged.
- [ ] **Step 4:** Commit: `refactor: Mac-only code behind target_os = "macos"; Linux compiles`.

### Task 6: Admin actions on Linux: low ports and HTTPS trust

**Files:**
- Create: `app/src-tauri/src/linuxadmin.rs` (`#[cfg(target_os = "linux")]`)
- Modify: `admin.rs` (`trust_ca` Linux body), `lib.rs` (commands), setup wizard screen in `app/src/` (the step that installs servers), `settings.rs` (existing Apache/nginx port fields)

**Interfaces:**
- `pub fn low_ports_allowed() -> bool` — reads `/proc/sys/net/ipv4/ip_unprivileged_port_start`, true when `<= 80`.
- `pub fn allow_low_ports() -> Result<(), String>` — one `run_as_admin`: write `/etc/sysctl.d/60-nexdb-ports.conf` with `net.ipv4.ip_unprivileged_port_start=80`, then `sysctl --system`.
- Tauri commands `linux_low_ports() -> bool`, `linux_allow_low_ports() -> Result<(), String>`.
- `trust_ca` on Linux: one `run_as_admin` copying the CA to `/usr/local/share/ca-certificates/nexdb-local-ca.crt` + `update-ca-certificates`; then, as the user, `certutil -d sql:$HOME/.pki/nssdb -A -t C,, -n "NexDB local CA" -i <ca>` and the same for each Firefox profile `cert9.db` folder under `~/.mozilla/firefox` and `~/snap/firefox/common/.mozilla/firefox`. Missing `certutil` → message: install `libnss3-tools` (also a `.deb` dependency, Task 10).

- [ ] **Step 1: Failing tests:** `sysctl_file_text() == "net.ipv4.ip_unprivileged_port_start=80\n"`; `low_ports_from("1024\n") == false`, `low_ports_from("80\n") == true`, `low_ports_from("0\n") == true`; `firefox_profiles(<temp home with two profiles, one without cert9.db>)` returns only the one with `cert9.db`.
- [ ] **Step 2:** Push; FAIL.
- [ ] **Step 3:** Implement; setup wizard on Linux: when `!linux_low_ports()`, one step "Let NexDB use port 80" with button → `linux_allow_low_ports`; on error (cancel), set Apache/nginx ports to 8080/8443 and show: "NexDB will use port 8080, so your sites open as myshop.test:8080. You can switch to port 80 later in Settings."
- [ ] **Step 4:** `linux-check` green. Commit: `feat(linux): port 80 with one password prompt; trust NexDB's certificate`.

### Task 7: License storage on Linux

**Files:**
- Modify: `app/src-tauri/src/license.rs` (`dpapi` module: split the key store), `Cargo.toml` (`[target.'cfg(target_os = "linux")'.dependencies] keyring = { version = "3", features = ["sync-secret-service", "crypto-rust"] }`)

**Interfaces:**
- Same `dpapi` API as today (encrypt/decrypt of the license file, `NXK1` format). Only the 32-byte key source differs on Linux: `keyring::Entry::new("com.jamrsx.nexdb", "nexdb-license-key")`; if that errors (no service, locked, declined) → `fallback_key() = Sha256("nexdb-license-v1:" + machine_id)`.
- File header records which key was used (`NXK1` keyring, `NXF1` fallback) so a file stays readable when the keyring appears later.

- [ ] **Step 1: Failing tests (Linux):** `fallback_key` is 32 bytes, stable for one machine id, different for another; a file written with the fallback (`NXF1`) decrypts even when the keyring now works; tampered ciphertext → error, not a panic.
- [ ] **Step 2:** Push; FAIL. **Step 3:** Implement. **Step 4:** `linux-check` green; Mac `keychain_file_tests` untouched and green.
- [ ] **Step 5:** Commit: `feat(linux): license key in Secret Service, encrypted file fallback`.

### Task 8: Terminals, "PHP for other terminals", Trash

**Files:**
- Modify: `syspath.rs` (`put_first`, `read_paths` Linux bodies), `terminal.rs` (Linux shell command), `recyclebin.rs` (Linux `list`/`restore`), `Cargo.toml` (`trash = "5"` for Linux if not already present)

**Interfaces:**
- `put_first` on Linux: the existing marked block (`profile_block`) in `~/.profile` and `~/.bashrc` (created if missing), and `~/.zshrc` only if it exists; `on == false` removes it from all three.
- Terminal on Linux: `$SHELL -l` (bash default); the zsh `ZDOTDIR` wrapper stays Mac-only.
- Recycle bin on Linux: delete with `trash::delete`, list with `trash::os_limited::list` filtered to items whose original parent is the www folder, restore with `trash::os_limited::restore_all`.

- [ ] **Step 1: Failing tests (Linux, temp `HOME`):** block added once to `.profile` and `.bashrc`, not to `.zshrc` when absent, added to `.zshrc` when present; removed cleanly with the user's own lines untouched; recycle → listed → restore puts the folder back (real temp folder).
- [ ] **Step 2:** Push; FAIL. **Step 3:** Implement. **Step 4:** green. Commit: `feat(linux): bash PATH block, terminals, Trash restore`.

### Task 9: Frontend on Linux; tray and start-at-login

**Files:**
- Modify: `app/src/lib/os.ts`, `app/src/lib/macWording.ts` (rename nothing; add Linux phrases), `app/src-tauri/src/tray.rs`
- Test: `app/src/lib/os.test.ts` (use the project's existing frontend test runner; if none, a Rust-free check via `npm run build` + a small Vitest file is the builder's call)

**Interfaces:**
- `os.ts`: `export const isLinux = /Linux/.test(ua) && !/Android/.test(ua)`; `export const isUnix = isMac || isLinux`; `SEP`, `isFullPath`, `EXAMPLE_ROOT` (`/home/you/NexDB` on Linux) use `isUnix`; `COMPUTER` stays "PC" on Linux.
- Wording on Linux: "Windows asks…" → "Ubuntu asks for your password…", "Recycle Bin" → "Trash", "File Explorer" → "Files", Ctrl shortcuts unchanged. Applied by the same mechanism as `macWording.ts`, chosen by OS.
- Tray on Linux: if creating the tray icon fails, set a flag so the window's close button minimises instead of hiding.
- Start at login on Linux: `~/.config/autostart/nexdb.desktop` (`Exec=<current exe> --tray`, `X-GNOME-Autostart-enabled=true`); remove on off.

- [ ] **Step 1: Failing tests:** `joinPath("/home/a/NexDB","www")` on a Linux user agent → `/home/a/NexDB/www`; `isFullPath("/home/a")` true; Rust: `desktop_entry("/opt/NexDB/nexdb")` contains `Exec="/opt/NexDB/nexdb" --tray`; tray-missing flag makes `close_behaviour()` return `Minimise`.
- [ ] **Step 2:** FAIL. **Step 3:** Implement. **Step 4:** green. Commit: `feat(linux): Linux paths and wording in the UI; tray fallback; autostart`.

### Task 10: Linux app build (`.deb` + AppImage)

**Files:**
- Modify: `app/src-tauri/tauri.conf.json` (`bundle.linux.deb.depends`)
- Create: `.github/workflows/linux-app.yml`, `docs/linux-test-checklist.md`

- [ ] **Step 1:** `depends`: `libwebkit2gtk-4.1-0`, `libayatana-appindicator3-1`, `libnss3-tools`, `policykit-1 | pkexec`, `xdg-utils`, plus each library Task 3 found missing (e.g. `libaio1 | libaio1t64`, `libnuma1`, `libncurses6`).
- [ ] **Step 2:** `linux-app.yml`: on push to `linux-port` and `workflow_dispatch`; `ubuntu-22.04`; same apt list as Task 0; `npx tauri build --bundles deb,appimage` with `TAURI_SIGNING_PRIVATE_KEY` / `_PASSWORD` secrets; upload `.deb`, `.AppImage`, `.AppImage.sig` as artifact `nexdb-linux`.
- [ ] **Step 3:** Push. Expected: green run, artifact with the three files.
- [ ] **Step 4:** `docs/linux-test-checklist.md` from `docs/macos-test-checklist.md`, for Ubuntu 26.04: install `.deb` (`sudo apt install ./NexDB_<v>_amd64.deb`); setup wizard; port-80 prompt (and cancel path once); Start all → `http://localhost`; project → `http://myshop.test` (password once); phpMyAdmin + new database; new terminal `php -v`, `composer -V`, `node -v`; mail; HTTPS site in Firefox and Chrome; close window → tray; Quit → `ss -ltnp` shows no NexDB server; AppImage after `sudo apt install libfuse2t64`. Each line: what to do, what you should see.
- [ ] **Step 5:** Commit: `build(linux): .deb and AppImage workflow; test checklist`. Then hand the artifact link and checklist to the user (Stage 3).

---

## Done when

`linux-check`, `linux-servers-check`, `macos-check` and Windows `cargo test` are green on `linux-port`; `linux-app` artifact has the `.deb` and AppImage; the checklist exists. Stubs left by Task 5 are listed for the Stage 4–5 plan.
