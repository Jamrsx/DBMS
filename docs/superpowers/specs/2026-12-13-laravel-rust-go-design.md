# NexDB 0.6.5: Laravel Rust and Laravel Go projects, Linux uninstaller

Date: 2026-12-13. Ships on Windows, Mac and Linux as 0.6.5 (same number everywhere).

## Why

Laravel released two new frameworks in beta this month: Laravel Rust (1 Dec 2026, Axum and
Tokio) and Laravel Go (2 Dec 2026, Go's own `net/http`). NexDB's promise is "your stack, one
click away": a user should get a working Laravel Rust or Laravel Go project without installing
Rust, Go or Laravel's new CLI by hand. That is the point of this release: make system setup for
these projects easy by installing whatever they need.

Linux 0.6.4 shipped without an in-app uninstaller (Settings says "comes in a later update, use
`sudo apt remove nex-db`"). 0.6.5 closes that gap.

## Goals

1. **Versions page** gets three new entries, installed and updated by NexDB into its own folder
   like PHP and Node: **Go**, **Rust** and the **Laravel CLI** (the `laravel` command).
2. **Projects → New project** gets two cards, **Laravel Rust** and **Laravel Go**, both marked
   **Beta**, in the existing "Laravel" group.
3. When a card's needs are missing, the card says exactly what is missing and offers an
   **Install** button right there (it installs through the same code as Versions). The user never
   has to leave the form.
4. **Licensed only.** These entries and cards work only on a paid license or trial. Free users
   see them with a lock and "Available on paid plans" (an honest nudge: the paid plan really does
   the install for them).
5. **Linux uninstaller** in Settings → Updates → Uninstall NexDB, doing on Linux what the Mac one
   does on the Mac, with one password prompt.

## Non-goals

- No `.test` address for Laravel Rust/Go projects. They run with `laravel dev` (its own server,
  queue worker and Vite) at `127.0.0.1:8000`, like the Next.js card, which also gets a run hint
  instead of an Apache site.
- No plain Rust or Go starters, no Python starters, no other new templates.
- No change to Free mode beyond showing the locked entries.

## Anti-goals (would be a failure even if it works)

- A Free user can install Go/Rust or create these projects (a paid feature leaking).
- A multi-GB download starts without the user seeing its size first (Rust on Windows is the risk).
- The uninstaller deletes the user's projects or the NexDB folder without asking. Keeping the
  folder stays the default, as on Windows and Mac.
- Technical errors shown raw. Every failure gets a plain sentence (HCI rule) and, for Linux, a
  docs topic (docs rule).

## Approaches considered

- **A. NexDB installs Go, Rust and the Laravel CLI (chosen by the user).** Matches the goal; more
  work, and Rust on Windows carries a toolchain risk (below).
- B. Use the user's own Go and Rust; NexDB only detects them and links install guides. Cheap, but
  the user does the hard part, which misses the goal.
- C. Install them only from New project, with no Versions entries. Simpler, but the user can't
  see or update them, which breaks the "everything lives in Versions" pattern.

## Decided

### Versions: Go, Rust, Laravel CLI

- New catalog tools `go`, `rust` and `laravel` (`catalog.rs` `Tools`, `Tools::get`,
  `catalog/build-catalog.mjs`), in a new Versions section "Rust, Go and Laravel" (exact
  section name is the builder's call).
- Sources are official only, checksummed like every other catalog download:
  - Go: go.dev's release archives; checksums come from go.dev's download JSON. Needs Go 1.27+.
  - Rust: `rustup-init` from static.rust-lang.org, with its published `.sha256`. NexDB runs it with
    `RUSTUP_HOME` and `CARGO_HOME` inside the NexDB folder (`bin/rust`), `--no-modify-path`, so
    it never touches the user's own Rust or shell files. Needs Rust 1.99+.
  - Laravel CLI: the official installer that `laravel new <app> --rust` / `--go` comes from. The
    builder confirms its download format and checksum source; if Laravel offers no checksum,
    say so in the plan before shipping and pin the file's sha256 in the catalog.
- **Rust on Windows uses the GNU toolchain** (`x86_64-pc-windows-gnu`), which needs no
  Visual Studio. Risk: Rust libraries with C code may need a C compiler that toolchain doesn't
  fully ship. **First task of the plan: a spike** that creates and builds a real Laravel Rust
  project on Windows with the GNU toolchain. If it fails, the fallback is MSVC, and the Rust
  entry on Windows then tells the user that Microsoft's C++ Build Tools are needed, shows the
  size, and offers to install them (one UAC prompt). The spike's result decides which ships.
- NexDB's terminal and the project creation put NexDB's Go, Cargo and `laravel` on PATH, the way
  NexDB's PHP and Node are.
- Each entry shows its download size before installing. For Rust the total isn't published
  (rustup fetches the toolchain after `rustup-init`), so it shows an estimate ("about 600 MB")
  kept in the catalog. *(My call.)*
- Version floors: use the current release of each when the catalog is built; the floors above
  are the frameworks' stated minimums, checked against what the catalog finds. *(My call.)*
- The `laravel` CLI's form (standalone binary vs PHP/Composer package) is confirmed in the
  spike. If it needs PHP, it uses NexDB's PHP and Composer, which every install already has,
  and those join the card's needs list. *(My call.)*

### New project: Laravel Rust and Laravel Go cards

- New `Starter` kinds `laravel-rust` and `laravel-go` (`quickstart.rs`), cards in the Laravel
  group of `NewProjectWizard.tsx`, labelled **Beta**, with one plain line each, e.g.
  "Laravel in Rust, very fast. Beta: things may change."
- Needs per card: Laravel CLI, Node, Git, PostgreSQL, plus Rust (Rust card) or Go (Go card).
  The card lists only what is missing, each with an **Install** button (PostgreSQL included; it
  is already a Versions entry), and the Create button
  stays disabled until all are there.
- Creation runs `laravel new <name> --rust` / `--go` in `www` with NexDB's tools on PATH.
- **Database: PostgreSQL**, Laravel's default for both. NexDB starts its PostgreSQL if needed,
  creates the project's own database and user with a random password (same rule as MySQL
  projects: no superuser password in project files), and writes them into the project's config.
- Steps the user sees, e.g. "Creating the database", "Downloading Laravel Rust",
  "Building the app (the first build of a Rust app takes several minutes)", "Setting up the
  tables". The first Rust build is slow; the step text must say so.
- Done screen: run hint `laravel dev`, address `http://127.0.0.1:8000`, and an Open terminal
  button, like Next.js.

### Licensed only

- Install commands for `go`, `rust` and `laravel`, and creating the two new kinds, are
  **not** added to `tier.rs` `FREE_COMMANDS`, and the backend refuses them in Free mode,
  not only the UI. Where they share a command Free already allows (the generic install path),
  that command checks the tool id against the tier and refuses `go`, `rust`, `laravel` in
  Free. *(My call.)*
- Free mode UI: entries and cards visible with a lock and "Available on paid plans", linking to
  the existing upgrade flow.

### Linux uninstaller

`uninstall_app` on Linux does what `remove_from_mac` does, adapted:

- Stop NexDB's services; turn off open-at-login.
- Undo the PHP-for-other-terminals choice (`syspath::choose_none`).
- Remove the license key from the keyring and NexDB's local data and config folders.
- One `pkexec` prompt for everything that needs root: the `.test` lines in `/etc/hosts`,
  `/etc/sysctl.d/60-nexdb-ports.conf` (and set the port start back to Linux's default for the
  running system), NexDB's certificate in the system store, and removing the package
  (`apt-get remove -y nex-db`) when NexDB was installed from the `.deb`.
- AppImage: delete the AppImage file (`$APPIMAGE`) and any menu entry NexDB made for it.
- Browser certificate stores (Chrome's `~/.pki/nssdb`, Firefox profiles) cleaned without root.
- Order *(my call)*: ask about the NexDB folder first, then do the user-level cleanup, then one
  `pkexec` script that removes the package **last**, then NexDB quits.
- Asks whether to delete the NexDB folder; keeping it is the default. Projects outside it always
  stay.
- If the user cancels the password prompt: nothing that needs root is changed, and NexDB says
  what is left and the command to finish (`sudo apt remove nex-db`).
- Returns what couldn't be done, shown in plain words, as on the Mac.

### Release extras (house rules)

- Changelog entry and a Nex tour in practice mode (dummy data, nothing on the PC changes) for:
  the new Versions entries, the two cards, the Linux uninstaller.
- Website docs (db.nexiodev.site): topics for Laravel Rust/Go projects and for the Linux
  uninstaller; each Linux problem the builder finds gets a docs fix.
- Release via the `nexdb-release` skill (Windows, Mac, Linux).

## Constraints

- Tauri 2 / Rust backend, React frontend; follow existing catalog, Versions and quickstart code.
- Nielsen heuristics and plain-language rule for all new UI text.
- Ubuntu family on Linux, x86_64; macOS 13+ (Intel and Apple Silicon); Windows 10/11 x64.
- Both frameworks are betas: their CLI flags or defaults may change. Keep the commands in one
  place so a fix is one line.

## Left to the builder

- Exact Versions section name, card copy and icons.
- How the Laravel CLI's checksum is pinned if Laravel publishes none (must be stated in the plan).
- Go's install folder layout and how Versions lists Rust toolchain versions.
- Port clash handling if 8000 is busy (`laravel dev`'s own behaviour is acceptable if it says
  so plainly).
- Test layout; the existing pattern is pure helpers tested on every OS.
