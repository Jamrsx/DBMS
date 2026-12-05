# NexDB for Linux — design

Date: 2026-12-04. Branch: `linux-port` (from origin/main 876f448, 0.6.3 prep).
Status: design, waiting for approval. Nothing built yet.

## Intent

Ship NexDB on Linux as the same product as on Windows and Mac: one app that downloads its own
server programs (Apache, PHP, MySQL, …) into its own folder, sets up `.test` sites, and updates
itself. The user tests it on Ubuntu 26.04.1 Desktop (amd64) in a virtual machine on their PC,
then releases it beside the Windows and Mac builds.

Why: a third platform for the same paid product, following the Mac port (0.5.8) pattern.

## Goals

- Linux build of the current app (everything in 0.6.3, Free mode and trial included).
- Self-contained servers, like Windows and Mac: never `apt install php` / `mysql-server`.
- `myshop.test` works on port 80, with one admin password prompt during setup.
- In-app updates on Linux, same `latest.json` as Windows and Mac.
- Plain-language UI and Nielsen heuristics as everywhere else; a Nex tour for Linux-only steps.

## Non-goals (first Linux release)

- ARM Linux (Raspberry Pi, ARM laptops). x86_64 only.
- `.rpm`, Flatpak, Snap.
- MariaDB and Memcached (same as the first Mac release): show "No Linux download yet".
- Distros older than Ubuntu 22.04 / glibc 2.35.

## Anti-goals (a failure even if it runs)

- Any change in Windows or Mac behaviour. Linux code goes behind `target_os = "linux"`, and
  today's `not(windows)` code that is really Mac-only gets narrowed to `target_os = "macos"`.
- Installing or changing system packages without asking (only the one setup prompt and the
  `/etc/hosts` prompts, as on Mac).
- Labels that lie about versions (the Mac PHP 8.5-as-8.2 bug): every Linux build checks its
  own version, as `nexdb-servers` already does for Mac PHP.

## Constraints

- **Floor: Ubuntu 22.04 (glibc 2.35), x86_64.** Servers we build are built on an
  `ubuntu-22.04` GitHub runner so they run on 22.04 and newer (Ubuntu 24.04/26.04, Mint 21+,
  Pop!_OS 22.04+, Debian 12, Fedora 38+). The app itself is also built on `ubuntu-22.04`.
- **Test machine:** Ubuntu 26.04.1 Desktop in a VM. Ubuntu 24.04+ has no `libfuse2`, so the
  AppImage needs `sudo apt install libfuse2t64`; the `.deb` is the main download.
- Tauri on Linux needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`) and an app indicator library for
  the tray (`libayatana-appindicator3-1`); the `.deb` declares both as dependencies.
- Release process stays the `nexdb-release` skill: the user uploads files to
  Jamrsx/nexdb-releases. GitHub Actions minutes: Linux runners are cheap, unlike Mac.

## Decisions (made with the user)

1. **Own servers**, not the distro's packages.
2. **Port 80 with one prompt.** During setup NexDB asks once (via `pkexec`, Ubuntu's standard
   password dialog) to write `/etc/sysctl.d/60-nexdb-ports.conf` with
   `net.ipv4.ip_unprivileged_port_start=80` and apply it (`sysctl --system`). Ports 80 and 443
   then work for good, for every Apache/nginx version NexDB downloads later.
   *Claude's call (instead of `setcap` per binary, which would ask again after each server
   update). Trade-off, accepted: any program on that PC may use ports 80–1023.*
   If the user cancels the prompt: fall back to 8080/8443 and say so in plain words.
3. **Servers: the mix approach.**
4. **Supported: the Ubuntu family.** Officially Ubuntu 22.04+, Linux Mint 21+, Pop!_OS 22.04+,
   Debian 12. Fedora and others "may work" and get no Fedora-specific code or testing (no
   `update-ca-trust`, no Fedora package hints). The website says "Ubuntu 22.04 or newer, and
   Ubuntu-based systems".
5. **License without a keyring:** when no Secret Service answers (no GNOME Keyring/KWallet,
   or it's locked and the user declines), NexDB stores the license in its data folder,
   encrypted with a key derived from the hashed `/etc/machine-id`. Accepted: easier to tamper
   with than the keyring.

### Claude's calls (from the review)

- **Licenses:** a seat is a seat on any OS, as with Mac. The license server sends only a hashed
  machine id and needs no change; the website changes only on the download page.
- **Releases (user, 2026-12-04):** one shared version for Windows, Mac and Linux. The first
  Linux release is **0.6.4**, all three platforms; every later update ships to all three under
  the same number (0.6.5, …). The `nexdb-release` skill gains a Linux step.
- **No tray (plain GNOME without the AppIndicator extension):** when the tray icon can't be
  shown, closing the window minimises it instead of hiding it, so the app never becomes
  unreachable. Ubuntu ships the AppIndicator extension, so Ubuntu gets the tray.
- **Runner retirement:** if GitHub retires `ubuntu-22.04` runners (22.04 standard support
  ends April 2027), builds move into an `ubuntu:22.04` container on a newer runner; the floor
  stays 22.04.

### Approaches considered for Linux servers

| Approach | Trade-off | Picked |
|---|---|---|
| Build every server from source in `nexdb-servers` | Uniform, fully ours; slowest (MySQL builds take hours) | no |
| **Mix: official Linux downloads where they exist, build the rest** | Least build time, official checksums; catalog mixes two sources (it already does on Windows) | **yes** |
| Third-party portable bundles (e.g. static-php.dev releases) | Fastest; depends on others' release schedule and labels | no |

Per component:

| Component | Linux source |
|---|---|
| MySQL | Official generic tarball `mysql-<v>-linux-glibc2.28-x86_64.tar.xz` (cdn.mysql.com) |
| Node | Official `node-v<v>-linux-x64.tar.xz` (nodejs.org) |
| MongoDB | Official `mongodb-linux-x86_64-ubuntu2204-<v>.tgz` |
| Mailpit, cloudflared, ngrok | Official linux-amd64 releases |
| phpMyAdmin, Composer | Same files as Windows/Mac (PHP code) |
| Python | python-build-standalone `x86_64-unknown-linux-gnu` (as Mac uses it) |
| Git | The system's own (`git` from apt); if missing, NexDB says how to install it (as Mac uses xcode-select) |
| **PHP** | Built in `nexdb-servers` with static-php-cli (as Mac), same extension list, version check |
| **Apache, nginx, Redis, PostgreSQL** | Built in `nexdb-servers` on `ubuntu-22.04` (same `versions.txt`) |
| MariaDB, Memcached | None in the first release |

Builder: confirm each official download's glibc need is ≤ 2.35 and that it starts on a bare
Ubuntu 22.04 (MySQL generic needs `libaio1`/`libaio1t64` and `libncurses`; if a library is
missing on a bare system, bundle it in the server folder or make it a `.deb` dependency).

## How it gets built

### App code

`platform.rs` already holds the OS differences, with Windows and "not Windows" (in practice
Mac) sides. Add a Linux side. Linux replacements for what Mac does today:

| Area | macOS today | Linux |
|---|---|---|
| Per-user data | `~/Library/Application Support` | `$XDG_DATA_HOME` or `~/.local/share` |
| Install folder | `~/NexDB` | `~/NexDB` |
| Admin prompt | `osascript … with administrator privileges` | `pkexec sh -c …` |
| `/etc/hosts` | same file, osascript, flush mDNS | same file, pkexec; no cache flush needed (systemd-resolved reads /etc/hosts) |
| Port owner | `lsof` | `ss -ltnpH 'sport = :<port>'` (process name visible for own processes; others shown as "another program") |
| PHP for other terminals | `~/.zprofile` block | marked block in `~/.profile` and `~/.bashrc` (bash is Ubuntu's default); zsh users: `~/.zshrc` too if it exists |
| License storage | Keychain | Secret Service (GNOME Keyring) via the `keyring` crate; machine id from `/etc/machine-id` (hashed) |
| Open folder / file | `open` | `xdg-open` |
| Terminal | Terminal.app | `x-terminal-emulator` or `gnome-terminal`, `$SHELL -l` |
| Editors | `open -a` | `code`, `phpstorm`, `webstorm` commands on PATH |
| Trash | Finder (osascript) | `trash` crate (freedesktop trash); restore by moving back from `~/.local/share/Trash` |
| HTTPS certificate trust | `security add-trusted-cert` | system store: copy to `/usr/local/share/ca-certificates/` + `update-ca-certificates` (pkexec); browsers: `certutil` into `~/.pki/nssdb` (Chrome) and Firefox profiles — needs `libnss3-tools` |
| Start at login | LaunchAgent | `tauri-plugin-autostart` (`~/.config/autostart/*.desktop`) |
| Glass look | macOS vibrancy (`glass.rs`) | no system blur; Glass look falls back to the solid theme, option hidden or labelled |
| System scan | MAMP, Homebrew, … | XAMPP/LAMPP in `/opt/lampp`, apt-installed apache2/mysql/postgresql services, Docker |
| Wording | `macWording.ts` | Linux wording ("Files", "Terminal", no ⌘), Ctrl shortcuts as Windows |
| Uninstall | in-app, NexDB.app to Trash | in-app button removes NexDB's own changes (hosts lines, sysctl file, certificate, shell blocks, autostart, settings, optionally `~/NexDB`); then tells the user to remove the app (`sudo apt remove nex-db` for .deb, delete the file for AppImage) |
| Server lifetime | process group + PID sweep | same as Mac (POSIX) |

### Catalog

Add a `linux` block per line beside `macos` (`linux.x86_64` with url, size, sha256), read only on
Linux, same shape as `MacDownloads`. Lines without one show "No Linux download yet". Extend
`scripts/macos-servers/catalog.py` (or a sibling) to add Linux releases from `nexdb-servers`
and official Linux downloads.

### Server builds (`Jamrsx/nexdb-servers`)

New workflow "Build Linux servers" on `ubuntu-22.04`: PHP (static-php-cli), Apache, nginx, Redis,
PostgreSQL from `versions.txt`; each build checks its reported version; publishes a release
`linux-servers-<date>`.

### App builds (`Jamrsx/DBMS`)

- `linux-check.yml`: `cargo test` + frontend build on `ubuntu-22.04`, on pushes to `linux-port`.
- `linux-app.yml`: `tauri build --bundles deb,appimage` on `ubuntu-22.04`, signs updater
  artifacts with the existing `TAURI_SIGNING_PRIVATE_KEY` secret, uploads them as artifacts.
- `latest.json` gets `linux-x86_64` (AppImage). Builder: check whether the Tauri updater
  version in use can update a `.deb` install; if not, a `.deb` install shows "A new version is
  ready — download it" with a link instead of auto-updating.

### Website (C:\NexDB\www\nexdb)

Linux download (`.deb`, AppImage) and "Ubuntu 22.04 or newer, and Ubuntu-based systems (64-bit)" on the download page;
home page picks it for Linux visitors (same as the Mac pick).

## Stages (each ends with a check)

1. **Servers:** Linux server workflow in `nexdb-servers` green; catalog `linux` blocks for all
   components above. Check: every download starts `--version` on a bare 22.04 runner.
2. **App builds:** Linux code paths compile and tests pass in `linux-check`; `.deb` and AppImage
   artifacts exist.
3. **First test (user, Ubuntu 26.04 VM):** follow a `docs/linux-test-checklist.md` (adapted from
   the Mac one): install `.deb`, setup wizard, the port prompt, Start all, `http://localhost`,
   project → `myshop.test`, phpMyAdmin + new database, `php -v`/`composer -V`/`node -v` in a new
   terminal, mail, Quit leaves nothing running, uninstall.
4. **Fix rounds** until stage 3 passes.
5. **Gaps + Nex tour** (Linux-only steps in practice mode), Linux wording pass.
6. **Release:** merge `linux-port` to main (Windows and Mac checks still green), next version
   number after 0.6.3 per the versioning rule, files into `release/v<version>` via the
   `nexdb-release` skill, user uploads, website Linux download.

## Left to the builder

- Exact Rust module split (extend `platform.rs`, or a `linuxapp.rs` beside `macapp.rs`).
- Static vs. dynamic linking per built server, as long as stage 1's bare-22.04 check passes.
- How the `.deb` declares dependencies (Tauri `bundle.linux.deb.depends`).
- Order of fixes inside each stage.
