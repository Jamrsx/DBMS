# NexDB Mobile: design

Date: 2026-12-03. Status: approved by the owner on 2026-12-03.

## Why

Many of NexDB's students in the Philippines have a phone but no laptop. Today they can't build
websites the way NexDB lets PC users: PHP, a web server, a database and Node on their own device,
plus an editor and a preview. NexDB Mobile brings that to an Android phone or tablet, so a student
can build and test a PHP, Laravel or Node project on the phone, with no internet needed after setup.

## Who

Students with a budget Android phone (2–3 GB RAM, Android 10–16, often on prepaid mobile data).
Tablets are a second target. iPhone is out of scope (see Approaches).

## Goals

- Real PHP, Composer, Node + npm, Apache and MariaDB (plus SQLite) running on the phone.
- Fully offline after the tools are downloaded once.
- A code editor built for touch: file tree, syntax colours, a key bar with the symbols the phone
  keyboard hides.
- Preview of the running site inside the app and in the phone's browser.
- A simple database view (NexDB's own Database page, not phpMyAdmin).
- A terminal for `php artisan`, `composer`, `npm`, `git`.
- Four ways to get work off the phone: zip, GitHub, send to NexDB on a PC, Wi-Fi link with a QR code.
- Free mode on the phone, a one-tap 14-day free trial, and a phone-only Mobile Pro plan, all on the
  same NexDB license system and customer accounts as desktop.
- House rules: plain-language text, Nielsen's 10 heuristics, a Nex tour in practice mode for every
  new feature, "14-day free trial" wording everywhere.

## Non-goals (for now)

- iPhone/iPad.
- Google Play Store listing.
- NexHost, Docker, PostgreSQL, Redis, Mailpit, Python, several PHP versions side by side. These can
  come later as packs.
- `.test` domain names (Android doesn't let an app change the hosts file without root).

## Anti-goals (a failure even if it works)

- A phone that freezes, overheats or kills the app when a student starts the services.
- A student losing their projects, for example by uninstalling the app or changing phones.
- A student losing access to their own projects because of the license. (Like desktop, a license
  that can't check in for 30 days + 3 grace days drops to Free. Projects stay readable, editable
  and exportable in Free.)
- Promising something Android won't let us do.

## Constraints

- **Android only.** iOS doesn't let an app download or start PHP, Apache or MySQL.
- **Distributed as an APK from db.nexiodev.site**, next to the Windows and Mac downloads. No Play Store,
  so the app can link to GCash/Maya buying and download its own tool packs.
- **Google developer verification.** From 2027 (already enforced in Brazil, Indonesia, Singapore and
  Thailand since 2026-09-30), certified Android phones only install apps from registered developers.
  The owner registers once in the Android Developer Console before release. An unregistered APK can
  still be installed but shows an "unverified developer" warning and an extra step.
- **Running downloaded tools needs `targetSdkVersion 28`.** Apps targeting Android 10 (API 29) or
  newer can't run programs from their own data folder. Android 15–17 refuse to install apps below
  API 24 only, so 28 installs fine today. This is the main long-term risk (see Risks).
- **Budget phones.** Everything is tuned to fit next to the student's other apps in 2–3 GB RAM.
- **Mobile data costs money.** The APK stays small and packs download once, with their size shown first.
- **Code location.** The app lives in its own folder and git repo, `C:\Users\PC\Documents\NexDB-Mobile`
  (owner's choice). That path has no spaces, which Android build tools need. The desktop repo path
  ("Reverse Eng") has one. This design doc stays in the desktop repo, where NexDB's other specs are.

## Approaches

All approaches use **Tauri 2 for Android** as the app shell. The desktop app already uses Tauri 2, so
the React screens, license code and Nex carry over. A native Kotlin rewrite was dropped: it would mean
rebuilding every screen.

1. **A: own toolbox, installed like on the PC. CHOSEN.** The APK is small (~40 MB). On first
   launch it downloads PHP, Apache, MariaDB, Node, Composer and Git as packs from NexDB's servers,
   once, then everything runs offline. The tools are built the way Termux builds them, under
   NexDB's own app name. It needs `targetSdkVersion 28` so the app may run what it downloads.
   *Trade-off:* if Google one day stops installs of apps that old, we move to B.
2. **B: everything packed inside the APK.** All tools ship in the APK as native libraries, and the
   app targets the newest Android. *Trade-off:* ~200–300 MB APK, every PHP or Node update means
   downloading the whole app again, and students can't choose what to install.
3. **Dropped: PHP in WebAssembly** (the way WordPress Playground works) runs on iPhone too, but has no real
   MySQL, Composer or npm. That fails "Laravel and Node too".
4. **Dropped: a cloud workspace.** Fails "fully offline", costs mobile data and hosting per student.

**Owner picked A** (2026-12-03) because a small download and picking only what you need suit
budget phones and student data plans. *Our call:* tool builds must also be packable the B way, so a
switch later is a repackaging, not a rewrite.

## Decisions by the owner

- Android first, budget phones; iPhone not now.
- Fully offline after setup.
- Plain PHP + MySQL, Laravel and Node projects are all in scope.
- APK from the NexDB website.
- **Phone has its own plan: "NexDB Mobile Pro", ₱200 a month, phone only** (2026-12-03; replaces the
  earlier "one license for PC + phone" answer). Desktop licenses don't unlock the phone, and Mobile Pro
  keys don't unlock the PC.
- Free on the phone works like desktop Free: students can install PHP, Node, a web server and a
  database and start PHP and Node projects without paying.
- Layout **C**: tabs on phones (Files · Code · Preview · Terminal · DB), files + code + preview side
  by side on tablets and in landscape.
- All four ways to get work off the phone: zip, GitHub, send to PC, Wi-Fi link.
- Code in `C:\Users\PC\Documents\NexDB-Mobile`, its own repo.
- Approach A.

## Design

Items marked *(our call)* were decided while writing this. The owner can change any of them.

### 1. App shell

- Tauri 2 Android app (Rust core + React 19/TypeScript UI) in `NexDB-Mobile`, its own git repo
  (https://github.com/Jamrsx/nexdb-mobile, private; created by the owner).
- Package id `com.nexiodev.nexdb` *(our call)*. It must be fixed **before** the toolbox is built,
  because the tools' install path contains it (`/data/data/com.nexiodev.nexdb/files/usr`).
- `minSdkVersion 26` (Android 8), `targetSdkVersion 28` *(our call on min; 28 is required by A)*.
- CPU types: `arm64-v8a` and `armeabi-v7a`. Many Android Go budget phones run 32-bit Android on
  64-bit chips *(our call)*. `x86_64` builds only for the emulator.
- Code shared with the desktop app (license screens, Nex, Database page parts, colours and fonts from
  `app/DESIGN.md`) is **copied** into NexDB-Mobile at the start, with the source commit noted in a
  `SHARED.md`. A shared package comes later only if keeping copies in step becomes a chore *(our call)*.
- Own version numbers starting at 0.1.0, same rule as desktop (last digit up, 9 rolls over).

### 2. The toolbox

- Tools are built from a fork of `termux-packages`, with the app package set to `com.nexiodev.nexdb`.
  Builds run on GitHub Actions (Linux/Docker), not on the owner's Windows PC.
- **Packs** (our own simple format: `.tar.xz` + a manifest with files, size, sha256 and dependencies;
  no apt/dpkg on the phone):
  - `base`: shell, core tools, CA certificates. Ships inside the APK so the app works on first launch.
  - `php`: PHP 8.4 with pdo_mysql, pdo_sqlite, mbstring, openssl, curl, zip, gd, intl, fileinfo, sodium, bcmath.
  - `web`: Apache with PHP (same server as desktop's default; `.htaccess` works for school projects).
  - `mariadb`: MariaDB tuned small (buffer pool ~32 MB, performance_schema off).
  - `node`: Node LTS + npm.
  - `composer`, `git`.
  - `starter-laravel`, `starter-vite`: ready projects with `vendor/` or `node_modules/` included, so a
    first Laravel or Vite project works with no internet.
  - Shared libraries go in their own pack(s) so they aren't downloaded twice (layout is the builder's call).
- **Where packs live:** pack files on the Releases of the **public** termux-packages fork
  (`Jamrsx/nexdb-packs`), which has to be public for the GPL anyway, so phones can download without
  a token and Hostinger bandwidth isn't used up *(our call)*. A small signed index on db.nexiodev.site lists packs, versions, sizes and
  hashes, signed with Ed25519 like license tokens but with its own key *(our call)*.
- Free gets one default PHP and Node version. Other versions are a Full feature (owner's decision),
  built and pinned by us because Termux keeps only the newest of each.
- GPL compliance: the fork and build scripts are public, as the GPL packages require.

### 3. Running services on the phone

- Services run as child processes started by the Rust core, inside an Android **foreground service**
  with a notification ("NexDB is running: Apache, MariaDB", with a Stop button). Without it, Android
  kills them.
- Each project gets its own port from 8100 up, with Apache vhosts pointing at the project's web folder
  (`public/` for Laravel). Bound to `127.0.0.1`. The Wi-Fi link opens a project to the network only
  while sharing is on.
- MariaDB on 3306 (127.0.0.1). SQLite needs no service.
- Few processes (Apache prefork with 2–3 workers, one MariaDB) because Android 12+ kills apps with
  too many child processes (the "phantom process" limit). When Android kills a service, NexDB says
  so in plain words and offers Start again.
- Services stop when the student taps Stop, or after the app has been closed for 30 minutes
  *(our call, to save battery)*.

### 4. Screens (layout C)

- **Home:** projects list, services status with one Start/Stop, packs to install, license state.
- **Project screen**, with tabs on phones (side-by-side panes on tablets and in landscape):
  - **Files:** tree, new/rename/delete (delete goes to a NexDB recycle bin), import from the phone
    (Android file picker), image preview.
  - **Code:** CodeMirror 6 (Monaco works badly on touch). Colours for PHP, HTML, CSS, JS/TS, JSON, SQL,
    Blade, `.env`. Autosave, undo, find/replace, pinch to change text size, line wrap. **Key bar** above
    the keyboard: Tab, `< > / { } ( ) [ ] ; $ = " '`, arrows, Esc, Ctrl.
  - **Preview:** in-app web view of the project's port, reloads on save. "Open in Chrome" button.
    PHP errors shown in plain words, with the raw text one tap away.
  - **Terminal:** xterm.js on a real terminal (PTY) in the Rust core, with the same key bar.
  - **DB:** NexDB's own Database page (tables, rows, SQL, export) for MariaDB and SQLite.
- **Settings:** license, packs (installed, sizes, update, remove), storage, backups, about/updates.
- Nex: practice-mode tour on first launch and for each new feature.

### 5. Projects

- New project: Plain PHP, PHP + MySQL starter (login + CRUD), Laravel, Node (Express), Vite + React.
  Laravel and Vite + React are Pro templates and use the starter packs so they work offline. Free
  users see them with a Pro badge, a "Try free for 14 days" button, and a short "or set it up yourself"
  link to a help page with the manual steps. `composer install`/`npm install` for
  other packages need internet, and NexDB says so before starting.
- Each project can have its own MariaDB database and user, made on creation (like desktop quick-start).
- Projects live in the app's private storage, so Apache and PHP can read them fast and safely.
- **Keep a copy:** because uninstalling an Android app deletes its private storage, NexDB copies each
  project (code + database dump) to `Documents/NexDB` in shared storage, automatically and on demand.
  Before uninstalling isn't something an app can catch, so the copy is on by default and Home shows
  when the last copy was made *(our call)*.
- **Restore:** on first launch (after a reinstall or on a new phone) NexDB finds copies in
  `Documents/NexDB` and offers to bring them back, code and database. Signing in again on a new
  phone counts as a move of the Mobile Pro license (10 a month, like desktop). Restore is part of the MVP
  *(our call)*.

### 6. Getting work off the phone

- **Zip:** share sheet or save to Downloads. Option to leave out `vendor/` and `node_modules/`.
  Database dump included.
- **GitHub:** sign in with GitHub's device code flow (no password typed into NexDB), create a repo,
  commit and push. Uses the `git` pack.
- **Send to PC:** phone and PC on the same Wi-Fi. Needs Mobile Pro on the phone. The PC side
  receives in any NexDB, Free included, for example a school lab PC *(our call)*. The PC shows a code
  from the phone before accepting, so nobody else on the Wi-Fi can push a project. The desktop NexDB finds the
  phone (mDNS; desktop already uses `mdns-sd`) and receives the project zip + database dump, then sets
  it up like an imported project. **Needs a desktop update too:** it ships in the desktop's normal
  next release (the `macos-port` line that carries Free), on Windows and Mac *(our call)*.
- **Wi-Fi link:** QR code with the phone's address and the project's port, like desktop's Share on
  Wi-Fi. Only while sharing is on.

### 7. License, Free and the 14-day free trial

- **Mobile license is separate from desktop (owner's decision).** There is exactly **one** mobile
  plan: Mobile Pro, ₱200 a month, one phone at a time. No 6-month or yearly mobile plans. It is bought
  on the website like desktop keys and works only in NexDB Mobile. Desktop plans stay as they are, so
  no change to licenses already sold.
- On the website, plans get a `platform` (`desktop` or `android`; existing plans are `desktop`). The
  activate/check/unlink API takes `platform`. A request with no `platform` (every desktop build) counts as
  `desktop`. The server refuses a key whose plan is for the other platform, with a plain message
  ("This key is for NexDB Mobile. Open NexDB on your phone to use it."). So old desktop builds can't use
  a Mobile Pro key and need no update. The signed token carries `platform`, and each app also checks
  it *(our call)*.
- Monthly renewal is a new purchase each month (GCash/Maya QR or PayMongo). No automatic charging.
  Reminders before the month ends use the website's existing expiry reminders *(our call)*.
- One customer account can hold desktop and Mobile Pro licenses.
- Phone machine id: hash of `Settings.Secure.ANDROID_ID`. The stored license file is encrypted with an
  Android Keystore key (instead of DPAPI on Windows).
- Same rules as desktop: activate once online, check in at least every 30 days, clock-rollback
  guard, 3 grace days, customer account sign-in.
- **Free on the phone (owner confirmed 2026-12-03):** one default PHP and Node version, Apache,
  MariaDB/SQLite, Node + npm, editor, preview, terminal, DB view, zip export, keep-a-copy of the latest
  version + restore, Plain PHP / PHP + MySQL / Node (Express) projects.
- **Laravel and React in Free: do it yourself, not blocked (owner's decision, 2026-12-03, replaces
  the earlier "block making and running").** Free users may set up Laravel or React on their own
  with internet: download Composer by hand (`php` + the Composer installer), then `composer
  create-project laravel/laravel`, `npm create vite@latest`, or any way they know. NexDB serves and
  previews those projects like any other. Nothing is blocked.
  - When a Free user starts one of these by hand (`composer`, `laravel new`, `npm create vite`,
    `create-react-app`, `create-next-app`), or opens a Laravel/React project NexDB detects (an
    `artisan` file, or `react` in `package.json`), NexDB shows a friendly, dismissible tip once per
    project: "You can set this up yourself. Mobile Pro does it for you in one tap: Composer, the
    project, `.env`, database and packages, even offline. Try it free for 14 days." Buttons: "Try Pro
    free" and "I'll do it myself". Ticking "Don't show again" hides it for good.
- **When Mobile Pro ends** (owner confirmed 2026-12-03): everything already installed or set up
  stays and keeps working: Composer, other PHP/Node versions, Laravel/React projects. Nothing is removed,
  because a Free user could install the same things by hand, and removing them would break students'
  projects. What stops is the Pro *actions*: one-tap templates and automatic setup, installing new
  versions, GitHub push, Send to PC, Wi-Fi link, and making older backup copies (existing ones can
  still be restored).
- **Mobile Pro (owner confirmed 2026-12-03):** everything in Free, plus **automatic setup**: one-tap
  Composer pack, one-tap offline Laravel and Vite + React templates, and automatic setup of a
  Laravel/React project (`.env`, app key, database and user, `composer install`/`npm install` from
  the offline starter packs). Also other PHP/Node versions, GitHub, Send to PC, Wi-Fi link, extra
  backups (older copies). **No hosting** (no NexHost on the phone).
- Locks enforced in the Rust core with a deny-by-default command list, like desktop `tier.rs`. Copied
  from the released 0.6.3 Free code.
- **14-day free trial:** one tap, no email, once per device (website `trial_claims` keyed by the
  phone's hash). The phone trial is separate from a PC trial *(our call)*.
- **Upgrade** opens the website's buy page (GCash/Maya QR or PayMongo) in the phone's browser. Allowed
  because the app isn't on Play.

### 8. Website changes (db.nexiodev.site, repo nexDB-web)

- Download section: "Android" button next to Windows and Mac, and a short page on allowing installs
  from the browser and on the unverified-developer warning, in plain words.
- `latest-android.json` for the in-app updater. Pack index (signed).
- Plans: new `platform` column (migration; existing plans `desktop`), a "NexDB Mobile Pro · 1 month"
  plan at ₱200, shown on the home page as its own card. License API: `platform` check, phone trials.
  Admin and `/account` show which licenses are for phones.
- **Growth page (owner's request):** downloads for Windows, Mac and Android shown together, side by
  side, with the same totals and charts. Android counts come from the Download button clicks
  (`/download/android`) and the nightly snapshot, which also reads release download counts from
  `nexdb-mobile-releases`. Active phones and Mobile sales are shown next to the desktop ones.

### 9. Updates

- APKs are published on a separate **public** repo, https://github.com/Jamrsx/nexdb-mobile-releases (created by the owner), tagged
  `v0.1.0` and up *(our call)*. Not on `nexdb-releases`: the desktop updater and the website both read
  `nexdb-releases/releases/latest/download/latest.json`, so a phone release marked "Latest" there would
  break desktop updates and the Download button.
- The app checks `latest-android.json`, downloads the new APK, and hands it to Android's installer
  (`REQUEST_INSTALL_PACKAGES`). Signed with one release key kept safe. Losing it means users must
  uninstall to update, which deletes their projects.
- Packs update separately from Settings → Packs, with sizes shown first.

### 10. Build order

0. **Spike (throwaway):** test phone is the owner's Infinix (Dimensity 7020, 12 GB RAM, 64-bit).
   That is far above a budget phone, so the spike also runs on an `x86_64` Android emulator limited to
   3 GB RAM. The Windows emulator can't run 32-bit ARM images, so the 32-bit build is checked on a real 2–3 GB
   phone borrowed before the public release *(our call)*. Infinix's XOS battery manager is a good test of Android killing
   background work. A `targetSdkVersion 28` Tauri app
   downloads PHP + Apache built under `com.nexiodev.nexdb`, starts them in a foreground service and
   shows a PHP page, then MariaDB. **Pass** *(our call)*: PHP + Apache + MariaDB together use under
   400 MB RAM; services start in under 15 s; they survive 30 minutes of normal use, including 10
   minutes with the app in the background and the screen off; both `arm64-v8a` and `armeabi-v7a`
   builds run. **If this fails, stop and revisit approach B.**
1. Toolbox build pipeline (termux-packages fork on GitHub Actions) and pack index.
2. App MVP: Home, packs, services, projects (Plain PHP, PHP + MySQL), editor, preview, terminal, DB,
   keep-a-copy, Free mode.
3. License, 14-day free trial and the website (plan `platform`, Mobile Pro plan, download page, updater JSON).
4. Node, Composer, Laravel and Vite starters.
5. Getting work off the phone: zip, Wi-Fi link, GitHub, Send to PC (with the desktop update).
6. Tablet/landscape layout, Nex tours, first public release 0.1.0.

## Risks

- **Google raises the install floor above API 28.** Then move to approach B (all tools inside the APK
  as native libraries). Tool builds are kept packable that way from day one.
- **Android killing child processes** (phantom process limit, battery savers on Xiaomi/Oppo/Vivo/realme
  budget phones). Mitigation: foreground service, few processes, plain-language help per brand on
  turning off battery limits for NexDB.
- **Students losing work** on uninstall or a new phone. Mitigation: keep-a-copy on by default, zip,
  GitHub, Send to PC.
- **Developer verification** for 2027. The owner registers before release.
- **Release signing key loss.** Keep it backed up offline.
- **Termux package fork upkeep.** Keep the pack list short. Termux only keeps the newest version of
  each package, so pinned versions are built and stored by us.

## Left to the builder

- Exact pack split and shared-library layout.
- How the Rust core gets Android paths and the foreground service (Tauri Android plugin in Kotlin).
- PTY implementation on Android (bionic has `openpty`; check `portable-pty` works or write a small one).
- Editor details beyond the list above, CodeMirror language packages.
- Apache vs PHP-FPM wiring, as long as `.htaccess` works and process count stays low.
- How the shared desktop code is copied and kept in step.
- Test plan, keeping the owner's lean-testing rule (one real-phone run per phase, few screenshots).
