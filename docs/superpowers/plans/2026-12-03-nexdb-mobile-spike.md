# NexDB Mobile, part 0: Spike Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove or disprove approach A: a `targetSdkVersion 28` Tauri 2 Android app downloads PHP, Apache and MariaDB built for `com.nexiodev.nexdb`, runs them on the phone, and passes the spec's bar for RAM, startup time and survival.

**Architecture:** The tools are built by a public fork of `termux-packages` with the app package name changed, on GitHub Actions, as one bootstrap zip per CPU type. A throwaway Tauri app (`NexDB-Mobile/spike/`) downloads the zip into `/data/data/com.nexiodev.nexdb/files/usr`, starts `httpd` and `mariadbd` as child processes while a Kotlin foreground service keeps the app alive, and shows RAM per process.

**Tech Stack:** termux-packages (bash, Docker), GitHub Actions, Tauri 2 (Rust + React/TypeScript, Vite), Kotlin (Android foreground service), Android SDK/NDK, adb.

**Spec:** `docs/superpowers/specs/2026-12-03-nexdb-mobile-design.md` (sections Constraints, 1, 2, 3, 10 step 0)

**This is plan 0 of 7.** The later plans are written only after this spike passes, each after the one before lands:
1. Toolbox pipeline and signed pack index (`nexdb-packs`, db.nexiodev.site)
2. App MVP: Home, packs, services, projects, editor, preview, terminal, DB, keep-a-copy + restore, Free mode
3. License, 14-day free trial, Mobile Pro plan, website (`platform`, download page, Growth page, updater JSON)
4. Node, Composer, Laravel and Vite + React automatic setup and offline templates
5. Getting work off the phone: zip, Wi-Fi link, GitHub, Send to PC (plus the desktop update)
6. Tablet/landscape layout, Nex tours, release 0.1.0 to `nexdb-mobile-releases`

## Global Constraints

- Package id `com.nexiodev.nexdb`. Tool prefix `/data/data/com.nexiodev.nexdb/files/usr`. No `com.termux` path may remain in a built binary.
- `minSdkVersion 26`, `targetSdkVersion 28` (needed so the app may run what it downloads).
- CPU types built: `aarch64` (→ `arm64-v8a`), `arm` (→ `armeabi-v7a`), `x86_64` (emulator only).
- Services bind `127.0.0.1` only. Apache on `8100`, MariaDB on `3306`.
- MariaDB: `innodb_buffer_pool_size=32M`, `performance_schema=OFF`. Apache prefork with at most 3 workers.
- Pass bar: PHP + Apache + MariaDB together under **400 MB** RAM, start in under **15 s**, survive **30 minutes** of normal use including **10 minutes** in the background with the screen off. `arm64-v8a` and `armeabi-v7a` builds are both produced. arm64 runs on the Infinix and x86_64 on a 3 GB emulator. armeabi-v7a runs on a borrowed 32-bit phone before the public release.
- Spike code is throwaway: it lives in `NexDB-Mobile/spike/` and is not reused in plan 2 without review.
- Repos: tools fork `https://github.com/Jamrsx/nexdb-packs` (public, GPL); app `https://github.com/Jamrsx/nexdb-mobile` (private), cloned at `C:\Users\PC\Documents\NexDB-Mobile`.
- Lean testing: one measured run per device, no repeated polling, few screenshots.

## Review Focus

1. **Install interrupted** (app closed or data drops mid-download): the next Install must start clean, not leave a half `usr/`. Covered by the staging folder in Task 3, test `install_replaces_partial_staging`.
2. **Start pressed twice, or Start after Android killed one service:** no second `httpd`/`mariadbd`, and the dead one restarts. Task 4, test `start_skips_running_and_restarts_dead`.
3. **Port 8100 or 3306 already taken** (another app, an old run): a plain error naming the port, not a silent hang. Task 4, test `start_reports_busy_port`.
4. **Phone rebooted:** stale pid/socket files from the last run must not block Start. Task 4, test `stale_pid_files_are_ignored`.
5. **Low storage** (budget phones): Install checks free space before downloading and says how much is needed. Task 3, test `install_refuses_when_space_is_short`.

---

### Task 1: Tool builds under `com.nexiodev.nexdb`

**Files (in a new public fork `Jamrsx/nexdb-packs` of `termux/termux-packages`):**
- Modify: `scripts/properties.sh` (app package name)
- Create: `.github/workflows/nexdb-bootstrap.yml`
- Create: `NEXDB.md` (what was changed and why, for GPL readers)

**Interfaces:**
- Produces: GitHub release `spike-1` on `Jamrsx/nexdb-packs` with assets `bootstrap-aarch64.zip`, `bootstrap-arm.zip`, `bootstrap-x86_64.zip`. Each is a standard Termux bootstrap: the `usr/` tree plus `SYMLINKS.txt` (lines `TARGET←LINKPATH`). Download URL pattern: `https://github.com/Jamrsx/nexdb-packs/releases/download/spike-1/bootstrap-<arch>.zip`.

- [ ] **Step 1: Fork and set the package name**

The owner creates the public fork `Jamrsx/nexdb-packs` on GitHub (or `gh repo fork termux/termux-packages --fork-name nexdb-packs --clone=false`). In `scripts/properties.sh`, set the app package name variable (`TERMUX_APP__PACKAGE_NAME` in current upstream) to `com.nexiodev.nexdb`. Check that `TERMUX_PREFIX` is derived from it and now resolves to `/data/data/com.nexiodev.nexdb/files/usr`.

- [ ] **Step 2: Add the bootstrap workflow**

`nexdb-bootstrap.yml`: manual trigger (`workflow_dispatch`), matrix `arch: [aarch64, arm, x86_64]`, `timeout-minutes: 360`. Each job runs
`./scripts/run-docker.sh ./scripts/build-bootstraps.sh --architectures ${{ matrix.arch }} --add php,apache2,php-apache,mariadb`
and uploads `bootstrap-${{ matrix.arch }}.zip` to release `spike-1`. Check `build-bootstraps.sh --help` first: if the flag names differ, use the upstream ones. If a job runs out of time, split it. Build the packages one at a time with `build-package.sh -a <arch> <pkg>` in separate steps, caching `output/` between steps with `actions/cache`, then build the bootstrap from the cached debs.

- [ ] **Step 3: Run it and check the result**

Run the workflow. When it finishes, download `bootstrap-aarch64.zip` and run:
```bash
unzip -l bootstrap-aarch64.zip | grep -E 'bin/(php|httpd|mariadbd|mariadb-install-db)$'
unzip -p bootstrap-aarch64.zip bin/php | strings | grep -c com.termux
unzip -p bootstrap-aarch64.zip bin/php | strings | grep -m1 /data/data/com.nexiodev.nexdb/files/usr
```
Expected: four lines from the first command, `0` from the second, one path from the third. Repeat the `com.termux` check for `bin/httpd` and `bin/mariadbd`. Also check `libexec/apache2/libphp.so` (or wherever `php-apache` puts it) exists. Record the three zip sizes for the report.

- [ ] **Step 4: Commit and push**

```bash
git add scripts/properties.sh .github/workflows/nexdb-bootstrap.yml NEXDB.md
git commit -m "nexdb: build under com.nexiodev.nexdb; spike bootstrap workflow"
git push
```

---

### Task 2: Spike app shell with `targetSdkVersion 28`

**Files (in `C:\Users\PC\Documents\NexDB-Mobile`, the clone of `Jamrsx/nexdb-mobile`):**
- Create: `spike/` (Tauri 2 app, React + TypeScript template)
- Modify: `spike/src-tauri/tauri.conf.json` (`identifier`, `productName`)
- Modify: `spike/src-tauri/gen/android/app/build.gradle.kts` (SDK levels, ABI filters)
- Create: `spike/src-tauri/gen/android/app/src/main/res/xml/network_security_config.xml`
- Modify: `spike/src-tauri/gen/android/app/src/main/AndroidManifest.xml`
- Create: `spike/README.md` (machine setup used, build command)

**Interfaces:**
- Produces: a debug APK that installs and opens on the Infinix and the emulator. `identifier` = `com.nexiodev.nexdb`. The web view may load `http://127.0.0.1:8100/`.

- [ ] **Step 1: Set up the Windows build machine**

Install Android Studio (SDK, NDK, platform-tools, an emulator), JDK 17, and the Rust targets `aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`. Set `JAVA_HOME`, `ANDROID_HOME`, `NDK_HOME`, and turn on Windows Developer Mode (Tauri's Android build uses symlinks). Write what was installed, with versions, in `spike/README.md`.

- [ ] **Step 2: Create the app**

In `NexDB-Mobile`: `npm create tauri-app@latest spike -- --template react-ts --manager npm`. Set `identifier` to `com.nexiodev.nexdb` and `productName` to `NexDB Spike`. Then `cd spike && npm install && npm run tauri android init`.

- [ ] **Step 3: Set SDK levels, ABIs and cleartext to localhost**

In `build.gradle.kts`: `minSdk = 26`, `targetSdk = 28`, `ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }`. `network_security_config.xml` allows cleartext for the domains `127.0.0.1` and `localhost` only. In the manifest, point `android:networkSecurityConfig` at it and add the permissions `INTERNET`, `FOREGROUND_SERVICE`, `WAKE_LOCK`.

- [ ] **Step 4: Build and install**

Run: `npm run tauri android build -- --debug --apk`, then `adb install -r <apk>` on the emulator (x86_64, 3 GB RAM, Android 14 or newer). Then
`adb shell dumpsys package com.nexiodev.nexdb | findstr targetSdk`
Expected: the app opens, and the output shows `targetSdk=28`.

- [ ] **Step 5: Commit**

```bash
git add spike
git commit -m "spike: Tauri 2 Android shell, com.nexiodev.nexdb, targetSdk 28"
```

---

### Task 3: Download and install the bootstrap

**Files:**
- Create: `spike/src-tauri/src/bootstrap.rs`
- Modify: `spike/src-tauri/src/lib.rs` (register commands)
- Modify: `spike/src-tauri/Cargo.toml` (`reqwest` with `rustls-tls` and no default features, `zip`, `tokio`)

**Interfaces:**
- Produces:
  - `pub const FILES: &str = "/data/data/com.nexiodev.nexdb/files";` and `pub fn prefix() -> PathBuf` (`FILES/usr`)
  - `pub fn parse_symlinks(text: &str) -> Vec<(String, String)>`, which returns `(target, link_path)` pairs from `TARGET←LINKPATH` lines
  - `pub fn is_elf(head: &[u8]) -> bool`
  - `pub fn install_zip(zip: &Path, files_dir: &Path, free_bytes: u64) -> Result<InstallReport, String>`
  - `#[derive(Serialize)] pub struct InstallReport { pub files: u32, pub bytes: u64, pub millis: u64 }`
  - Tauri command `spike_install() -> Result<InstallReport, String>`. It picks the asset from `std::env::consts::ARCH` (`aarch64`, `arm`, `x86_64`), downloads to `FILES/bootstrap.zip`, then calls `install_zip`.

- [ ] **Step 1: Write failing tests** (`#[cfg(test)] mod tests` in `bootstrap.rs`, run on the PC)

```rust
#[test] fn parses_symlink_lines() {
    let t = "php-fpm←./bin/php-fpm8\n\n../lib/libz.so.1←./lib/libz.so\n";
    assert_eq!(parse_symlinks(t), vec![
        ("php-fpm".into(), "./bin/php-fpm8".into()),
        ("../lib/libz.so.1".into(), "./lib/libz.so".into())]);
}
#[test] fn detects_elf() { assert!(is_elf(b"\x7fELF\x02\x01")); assert!(!is_elf(b"#!/bin/sh")); }
#[test] fn install_replaces_partial_staging() {
    // files_dir/usr-staging exists with junk from an interrupted run; install_zip of a tiny test zip
    // (one file bin/hello with ELF magic + SYMLINKS.txt "hello←./bin/hi") ends with: usr/bin/hello present
    // and mode & 0o700 == 0o700, usr/bin/hi a symlink to "hello", no usr-staging left, junk gone.
}
#[test] fn install_refuses_when_space_is_short() {
    // free_bytes smaller than 2 × the zip's uncompressed size → Err containing "MB free" and "needs",
    // and usr/ is untouched.
}
```

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test --manifest-path spike/src-tauri/Cargo.toml bootstrap`
Expected: compile errors or FAIL, because the functions don't exist yet.

- [ ] **Step 3: Implement**

`install_zip`: check space (needs 2 × the uncompressed size), extract to `files_dir/usr-staging` (deleting any old one first), apply `SYMLINKS.txt`, then `chmod 0700` on every regular file that `is_elf` or sits under `bin/` or `libexec/`. Then delete the old `usr` and rename staging to `usr`. Create `files_dir/home` and `usr/tmp`. Error messages are in plain words ("Not enough space: needs 310 MB, 120 MB free.").

- [ ] **Step 4: Run tests and see them pass**

Run: `cargo test --manifest-path spike/src-tauri/Cargo.toml bootstrap`
Expected: 4 passed.

- [ ] **Step 5: Commit**

```bash
git add spike/src-tauri
git commit -m "spike: download and install the bootstrap into files/usr"
```

---

### Task 4: Start, stop and measure Apache, PHP and MariaDB

**Files:**
- Create: `spike/src-tauri/src/services.rs`
- Create: `spike/src-tauri/src/conf.rs` (config text)
- Modify: `spike/src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `bootstrap::prefix()`, `bootstrap::FILES`
- Produces:
  - `pub fn httpd_conf(prefix: &Path, www: &Path) -> String` and `pub fn my_cnf(prefix: &Path, datadir: &Path) -> String`
  - `pub fn rss_kb(status_text: &str) -> Option<u64>` (parses `VmRSS:` from `/proc/<pid>/status`)
  - `#[derive(Serialize)] pub struct ProcInfo { pub name: String, pub pid: u32, pub rss_kb: u64 }`
  - `#[derive(Serialize)] pub struct StartReport { pub millis: u64, pub started: Vec<String>, pub skipped: Vec<String> }`
  - Tauri commands `spike_start() -> Result<StartReport, String>`, `spike_stop() -> Result<(), String>`, `spike_status() -> Vec<ProcInfo>`. `spike_status` lists every process whose `/proc/<pid>/exe` is inside `prefix()`, so all httpd workers are counted.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn httpd_conf_is_small_and_local() {
    let c = httpd_conf(Path::new("/p/usr"), Path::new("/p/www"));
    assert!(c.contains("Listen 127.0.0.1:8100"));
    assert!(c.contains("MaxRequestWorkers 3"));
    assert!(c.contains("LoadModule php_module"));
    assert!(c.contains("DocumentRoot \"/p/www\""));
}
#[test] fn my_cnf_is_small_and_local() {
    let c = my_cnf(Path::new("/p/usr"), Path::new("/p/home/mysql"));
    assert!(c.contains("bind-address=127.0.0.1")); assert!(c.contains("port=3306"));
    assert!(c.contains("innodb_buffer_pool_size=32M")); assert!(c.contains("performance_schema=OFF"));
}
#[test] fn reads_rss() { assert_eq!(rss_kb("Name:\thttpd\nVmRSS:\t  20480 kB\n"), Some(20480)); }
#[test] fn start_reports_busy_port() {
    // bind 127.0.0.1:8100 with a TcpListener first; port_free(8100) == false and the start error text
    // contains "8100" and "in use".
}
#[test] fn stale_pid_files_are_ignored() {
    // a pid file naming a pid that doesn't exist → is_running(pidfile) == false, and the file is deleted.
}
#[test] fn start_skips_running_and_restarts_dead() {
    // with fake pid files: a live pid (std::process::id()) → name in skipped; a dead pid → name in started.
}
```
(The last three need small helpers in `services.rs`: `port_free(port: u16) -> bool` and `is_running(pidfile: &Path) -> bool`. Tests use a temp folder, not the real prefix.)

- [ ] **Step 2: Run them and see them fail**

Run: `cargo test --manifest-path spike/src-tauri/Cargo.toml services conf`
Expected: FAIL.

- [ ] **Step 3: Implement**

On the first start, if `FILES/home/mysql` is empty, run `mariadb-install-db --datadir=… --auth-root-authentication-method=normal` and write `FILES/www/index.php`. It connects with PDO to `127.0.0.1:3306` as root and prints `PHP <version> · MariaDB <version> · OK`. Start `httpd -f <conf>` and `mariadbd --defaults-file=<cnf>` with the env `PREFIX`, `HOME=FILES/home`, `TMPDIR=<prefix>/tmp`, `PATH=<prefix>/bin`, `LANG=en_US.UTF-8`. Wait until both ports answer, at most 15 s. `StartReport.millis` measures from the tap to both ports answering. Stop with SIGTERM, then SIGKILL after 5 s.

- [ ] **Step 4: Run tests and see them pass**

Run: `cargo test --manifest-path spike/src-tauri/Cargo.toml`
Expected: all tests pass.

- [ ] **Step 5: Commit**

```bash
git add spike/src-tauri
git commit -m "spike: start/stop/measure Apache+PHP and MariaDB on 127.0.0.1"
```

---

### Task 5: Foreground service and the spike screen

**Files:**
- Create: `spike/src-tauri/gen/android/app/src/main/java/com/nexiodev/nexdb/NexdbService.kt`
- Modify: `spike/src-tauri/gen/android/app/src/main/java/com/nexiodev/nexdb/MainActivity.kt`
- Modify: `spike/src-tauri/gen/android/app/src/main/AndroidManifest.xml` (`<service android:name=".NexdbService" android:exported="false"/>`)
- Modify: `spike/src/App.tsx`

**Interfaces:**
- Consumes: `spike_install`, `spike_start`, `spike_stop`, `spike_status`
- Produces: a screen with buttons **Install tools**, **Start**, **Stop**, a status table (name, pid, RAM MB, total MB, refreshed every 5 s while the screen is open), an `<iframe src="http://127.0.0.1:8100/">`, and a log of each action with its time and result.

- [ ] **Step 1: Foreground service**

`NexdbService` calls `startForeground` with an ongoing notification titled "NexDB is running" (text "Apache, PHP and MariaDB") on a low-importance channel `nexdb_services`. `MainActivity.onCreate` starts it with `startForegroundService`. No stop logic is needed for the spike.

- [ ] **Step 2: Screen**

Wire the buttons to the commands. Show errors in plain words in the log, and the total RAM as a big number.

- [ ] **Step 3: Check on the emulator**

Build and install as in Task 2 Step 4. Tap Install tools, then Start.
Expected: the notification is visible, the iframe shows `PHP 8.x · MariaDB 11.x · OK`, the table lists the `httpd` and `mariadbd` processes, and the log shows the install time and start time.

- [ ] **Step 4: Commit**

```bash
git add spike
git commit -m "spike: foreground service and test screen"
```

---

### Task 6: Measure on real devices and decide

**Files:**
- Create: `spike/REPORT.md`
- Modify (desktop repo): `docs/superpowers/specs/2026-12-03-nexdb-mobile-design.md`, a "Spike result" line under Build order step 0

**Interfaces:**
- Consumes: the debug APK from Task 5.
- Produces: a pass/fail verdict against the Global Constraints bar, and the go/no-go for plan 1.

- [ ] **Step 1: Infinix run (owner's phone, arm64)**

The owner turns on Developer options → USB debugging and connects the phone. Install the APK, then tap Install tools and Start. Record the download size, the install time, `StartReport.millis` and the total RAM. Use the phone normally for 20 minutes (with NexDB in front and away), then lock the screen with NexDB in the background for 10 minutes. Then run
`adb shell "ps -A | grep -E 'httpd|mariadbd'"` and reload the iframe.
Expected for pass: the processes are still listed, the page still loads, RAM < 400 MB, start < 15 s. If Android killed anything, note when (`adb logcat -d | findstr -i "phantom kill nexdb"`) and whether turning off Infinix's battery limits for NexDB fixes it.

- [ ] **Step 2: Emulator run (x86_64, 3 GB RAM, Android 14+)**

Same steps, with a few other apps open in the background.

- [ ] **Step 3: Write `spike/REPORT.md`**

A table per device: download size, install time, start time, RAM per process and in total, survived 30 min (yes/no), killed by. Add the arm zip size, plus a note that the 32-bit run waits for a borrowed phone. End with a verdict: **PASS → write plan 1**, or **FAIL → what failed, and whether approach B would fix it**.

- [ ] **Step 4: Record and commit**

In `NexDB-Mobile`:
```bash
git add spike/REPORT.md && git commit -m "spike: device report"
```
In the desktop repo, add the one-line result to the spec, then:
```bash
git add docs/superpowers/specs/2026-12-03-nexdb-mobile-design.md
git commit -m "docs: NexDB Mobile spike result"
```
