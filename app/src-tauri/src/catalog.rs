//! Installable versions and the rules that label and recommend them.
//! The catalog is built by `catalog/build-catalog.mjs` and bundled at compile time.

use serde::{Deserialize, Serialize};

const BUNDLED: &str = include_str!("../../../catalog/catalog.json");

/// A new PHP line is only recommended once frameworks have had time to catch up.
const PHP_SETTLE_DAYS: i64 = 90;
/// Lines whose end of life is this close get an "ends soon" label.
const ENDS_SOON_DAYS: i64 = 180;

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub generated: String,
    pub components: Vec<CatalogComponent>,
    pub tools: Tools,
}

#[derive(Debug, Deserialize)]
pub struct Tools {
    pub composer: Tool,
    pub phpmyadmin: Tool,
    /// Portable Git (MinGit). Older catalogs don't have it.
    #[serde(default)]
    pub git: Option<Tool>,
    /// Mailpit, the mail catcher.
    #[serde(default)]
    pub mailpit: Option<Tool>,
    /// Redis for Windows (msys2 build).
    #[serde(default)]
    pub redis: Option<Tool>,
    /// PostgreSQL server binaries (EnterpriseDB's zip).
    #[serde(default)]
    pub postgres: Option<Tool>,
    /// Python with pip (python.org's NuGet package).
    #[serde(default)]
    pub python: Option<Tool>,
    /// Cloudflare's tunnel client, for public links to shared projects.
    #[serde(default)]
    pub cloudflared: Option<Tool>,
    /// MariaDB server (the official Windows zip), beside MySQL on its own port.
    #[serde(default)]
    pub mariadb: Option<Tool>,
    /// MongoDB Community server (the official Windows zip).
    #[serde(default)]
    pub mongodb: Option<Tool>,
    /// Memcached, built for Windows from its own source.
    #[serde(default)]
    pub memcached: Option<Tool>,
}

impl Tools {
    /// The tools the Versions page installs, by id (phpMyAdmin comes with setup instead).
    pub fn get(&self, id: &str) -> Option<&Tool> {
        match id {
            "composer" => Some(&self.composer),
            "git" => self.git.as_ref(),
            "mailpit" => self.mailpit.as_ref(),
            "redis" => self.redis.as_ref(),
            "postgres" => self.postgres.as_ref(),
            "python" => self.python.as_ref(),
            "cloudflared" => self.cloudflared.as_ref(),
            "mariadb" => self.mariadb.as_ref(),
            "mongodb" => self.mongodb.as_ref(),
            "memcached" => self.memcached.as_ref(),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Tool {
    pub version: String,
    pub download: Download,
    /// Mac builds of the same version, one per chip. See docs/macos-port.md.
    #[serde(default)]
    pub macos: Option<MacDownloads>,
    /// Linux build of the same version. See docs/superpowers/specs/2026-12-04-nexdb-linux-design.md.
    #[serde(default)]
    pub linux: Option<LinuxDownloads>,
}

/// Linux downloads: x86_64 only for now (built on Ubuntu 22.04, glibc 2.35 and newer).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinuxDownloads {
    #[serde(default)]
    pub x86_64: Option<Download>,
}

impl LinuxDownloads {
    /// The download for this PC's chip (none on ARM Linux, which has no builds yet).
    pub fn for_this_chip(&self) -> Option<Download> {
        if cfg!(target_arch = "x86_64") { self.x86_64.clone() } else { None }
    }
}

/// Mac downloads: Intel (`x64`) and Apple Silicon (`arm64`), same version on both.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacDownloads {
    #[serde(default)]
    pub x64: Option<Download>,
    #[serde(default)]
    pub arm64: Option<Download>,
    /// The oldest macOS this program runs on, when newer than NexDB's own (13.0). Node 24+ and
    /// Mailpit's official builds need macOS 13 or later; older Macs don't see them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_macos: Option<String>,
}

impl MacDownloads {
    /// The download for this Mac's chip, or none when this Mac's macOS is too old for it.
    pub fn for_this_chip(&self) -> Option<Download> {
        if let Some(min) = &self.min_macos {
            if !macos_at_least(&this_macos(), min) {
                return None;
            }
        }
        if cfg!(target_arch = "aarch64") { self.arm64.clone() } else { self.x64.clone() }
    }
}

/// Whether macOS version `have` (like "14.6.1") is at least `want` (like "13.5").
pub fn macos_at_least(have: &str, want: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    let (mut h, mut w) = (parts(have), parts(want));
    let n = h.len().max(w.len());
    h.resize(n, 0);
    w.resize(n, 0);
    h >= w
}

/// This Mac's macOS version, from `sw_vers` ("0" when it can't be read, so nothing extra shows).
fn this_macos() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output() {
        let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !v.is_empty() {
            return v;
        }
    }
    "0".into()
}

/// An official Windows x64 download and the checksum it must match.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Download {
    pub url: String,
    pub size: Option<u64>,
    pub checksum: Checksum,
    /// Only this folder of the archive is unpacked (Python's package keeps it in `tools`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subdir: Option<String>,
    /// The download is a program, not an archive: it is saved into the folder under this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checksum {
    /// "sha256" or "md5".
    pub algo: String,
    /// Lowercase hex.
    pub value: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CatalogComponent {
    pub id: String,
    pub name: String,
    pub lines: Vec<CatalogLine>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CatalogLine {
    pub line: String,
    pub latest: String,
    pub latest_date: Option<String>,
    pub line_released: String,
    pub lts: bool,
    pub lts_from: Option<String>,
    pub support_end: Option<String>,
    pub eol: Option<String>,
    pub security: bool,
    #[serde(default)]
    pub download: Option<Download>,
    /// Mac builds of this line's latest version, one per chip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos: Option<MacDownloads>,
    /// Linux build of this line's latest version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<LinuxDownloads>,
}

impl Catalog {
    /// The download for an exact component version, if the catalog has one.
    pub fn download_for(&self, id: &str, version: &str) -> Option<&Download> {
        if let Some(tool) = self.tools.get(id) {
            return (tool.version == version).then_some(&tool.download);
        }
        self.components
            .iter()
            .find(|c| c.id == id)?
            .lines
            .iter()
            .find(|l| l.latest == version)?
            .download
            .as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Label {
    Recommended,
    Latest,
    Lts,
    SecurityFix,
    EndsSoon,
}

#[derive(Debug, Serialize)]
pub struct ComponentChoices {
    pub id: String,
    pub name: String,
    /// Newest first.
    pub versions: Vec<VersionChoice>,
    /// The version preselected in the wizard.
    pub recommended: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VersionChoice {
    pub line: String,
    pub version: String,
    pub released: Option<String>,
    pub eol: Option<String>,
    pub labels: Vec<Label>,
    /// Short plain-language caveat, e.g. "Security fixes only".
    pub note: Option<String>,
    /// False when no official Windows download is published yet.
    pub downloadable: bool,
    pub download_size: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Choices {
    pub catalog_date: String,
    pub components: Vec<ComponentChoices>,
    pub composer_version: String,
    pub git_version: Option<String>,
    /// The PHP that NexDB Free installs.
    pub free_php: Option<String>,
}

/// The PHP line NexDB Free installs. It stays here until a release deliberately changes it, so
/// Free doesn't move to a brand-new PHP when the paid recommendation does.
pub const FREE_PHP_LINE: &str = "8.3";

/// The newest patch of Free's PHP line, or the normal recommendation if that line can't be downloaded.
fn free_php(php: &CatalogComponent, today: i64) -> Option<String> {
    let choices = component_choices(php, today);
    choices
        .versions
        .iter()
        .find(|v| v.line == FREE_PHP_LINE && v.downloadable)
        .map(|v| v.version.clone())
        .or(choices.recommended)
}

pub fn bundled() -> Catalog {
    for_this_os(serde_json::from_str(BUNDLED).expect("bundled catalog.json is valid"))
}

/// Which OS's downloads a catalog is set up for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    Mac,
    Linux,
}

impl TargetOs {
    pub fn this() -> TargetOs {
        if cfg!(windows) {
            TargetOs::Windows
        } else if cfg!(target_os = "macos") {
            TargetOs::Mac
        } else {
            TargetOs::Linux
        }
    }
}

/// On a Mac or Linux PC, every download becomes that OS's build for this chip, or none when
/// there isn't one yet (the app then shows it as not available). Composer and phpMyAdmin are the
/// same files on every OS. On Windows nothing changes.
pub fn for_this_os(catalog: Catalog) -> Catalog {
    for_os(catalog, TargetOs::this())
}

pub fn for_os(mut catalog: Catalog, os: TargetOs) -> Catalog {
    let pick = |mac: &Option<MacDownloads>, linux: &Option<LinuxDownloads>| match os {
        TargetOs::Mac => mac.as_ref().and_then(MacDownloads::for_this_chip),
        _ => linux.as_ref().and_then(LinuxDownloads::for_this_chip),
    };
    if os == TargetOs::Windows {
        return catalog;
    }
    for c in &mut catalog.components {
        for l in &mut c.lines {
            l.download = pick(&l.macos, &l.linux);
        }
    }
    let t = &mut catalog.tools;
    for slot in [&mut t.git, &mut t.mailpit, &mut t.redis, &mut t.postgres, &mut t.python, &mut t.cloudflared, &mut t.mariadb, &mut t.mongodb, &mut t.memcached] {
        *slot = slot.take().and_then(|mut tool| {
            tool.download = pick(&tool.macos, &tool.linux)?;
            Some(tool)
        });
    }
    catalog
}

/// Labels and recommends every installable version as of `today` (days since 1970-01-01).
pub fn choices(catalog: &Catalog, today: i64) -> Choices {
    Choices {
        catalog_date: catalog.generated.clone(),
        components: catalog
            .components
            .iter()
            .map(|c| component_choices(c, today))
            .collect(),
        composer_version: catalog.tools.composer.version.clone(),
        git_version: catalog.tools.git.as_ref().map(|g| g.version.clone()),
        free_php: catalog.components.iter().find(|c| c.id == "php").and_then(|c| free_php(c, today)),
    }
}

fn component_choices(component: &CatalogComponent, today: i64) -> ComponentChoices {
    let mut lines: Vec<&CatalogLine> = component
        .lines
        .iter()
        .filter(|l| !l.eol.as_deref().and_then(parse_date).is_some_and(|eol| eol < today))
        .collect();
    lines.sort_by_key(|l| std::cmp::Reverse(parse_date(&l.line_released).unwrap_or(0)));

    let is_lts = |l: &CatalogLine| {
        l.lts || l.lts_from.as_deref().and_then(parse_date).is_some_and(|d| d <= today)
    };
    // Only versions with a published Windows download can be recommended.
    let installable = || lines.iter().copied().filter(|l| l.download.is_some());
    let recommended: Option<&CatalogLine> = match component.id.as_str() {
        "node" | "mysql" => installable().find(|l| is_lts(l)),
        "nginx" => installable().find(|l| is_even_minor(&l.line)),
        "php" => installable()
            .find(|l| parse_date(&l.line_released).is_some_and(|d| today - d >= PHP_SETTLE_DAYS)),
        _ => None,
    }
    .or_else(|| installable().next());

    let versions = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut labels = Vec::new();
            if recommended.is_some_and(|r| std::ptr::eq(r, *l)) {
                labels.push(Label::Recommended);
            }
            if i == 0 {
                labels.push(Label::Latest);
            }
            if is_lts(l) {
                labels.push(Label::Lts);
            }
            if l.security {
                labels.push(Label::SecurityFix);
            }
            if l.eol.as_deref().and_then(parse_date).is_some_and(|eol| eol - today <= ENDS_SOON_DAYS) {
                labels.push(Label::EndsSoon);
            }
            VersionChoice {
                line: l.line.clone(),
                version: l.latest.clone(),
                released: l.latest_date.clone(),
                eol: l.eol.clone(),
                labels,
                note: note_for(&component.id, l, is_lts(l), today),
                downloadable: l.download.is_some(),
                download_size: l.download.as_ref().and_then(|d| d.size),
            }
        })
        .collect();

    ComponentChoices {
        id: component.id.clone(),
        name: component.name.clone(),
        versions,
        recommended: recommended.map(|l| l.latest.clone()),
    }
}

fn note_for(id: &str, line: &CatalogLine, lts: bool, today: i64) -> Option<String> {
    let active_support_over = line
        .support_end
        .as_deref()
        .and_then(parse_date)
        .is_some_and(|end| end < today);
    match id {
        "php" if active_support_over => Some("Security fixes only".into()),
        "node" if !lts => Some("Short-lived Current release".into()),
        "mysql" if !lts => Some("Innovation release, short support".into()),
        "nginx" if !is_even_minor(&line.line) => Some("Mainline (newest features)".into()),
        _ => None,
    }
}

fn is_even_minor(line: &str) -> bool {
    line.split('.')
        .nth(1)
        .and_then(|m| m.parse::<u32>().ok())
        .is_some_and(|m| m % 2 == 0)
}

/// Days since 1970-01-01 for a `YYYY-MM-DD` date.
pub fn parse_date(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

pub fn today() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    secs.div_euclid(86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every checksum in the bundled catalog is only the hash, in lowercase hex of the right
    /// length. A value with a file name stuck to it fails every download as "tampered with".
    #[test]
    fn bundled_checksums_are_plain_hashes() {
        fn walk(v: &serde_json::Value, path: &str, bad: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(map) => {
                    if let (Some(algo), Some(value)) = (map.get("algo").and_then(|a| a.as_str()), map.get("value").and_then(|a| a.as_str())) {
                        let len = match algo {
                            "sha256" => 64,
                            "sha512" => 128,
                            "sha1" => 40,
                            "md5" => 32,
                            _ => 0,
                        };
                        if value.len() != len || !value.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) {
                            bad.push(format!("{path}: {value}"));
                        }
                    }
                    for (k, child) in map {
                        walk(child, &format!("{path}/{k}"), bad);
                    }
                }
                serde_json::Value::Array(items) => {
                    for (i, child) in items.iter().enumerate() {
                        walk(child, &format!("{path}[{i}]"), bad);
                    }
                }
                _ => {}
            }
        }
        let mut bad = Vec::new();
        walk(&serde_json::from_str(BUNDLED).unwrap(), "", &mut bad);
        assert!(bad.is_empty(), "bad checksums: {bad:?}");
    }

    fn line(line: &str, latest: &str, released: &str) -> CatalogLine {
        CatalogLine {
            line: line.into(),
            latest: latest.into(),
            latest_date: None,
            line_released: released.into(),
            lts: false,
            lts_from: None,
            support_end: None,
            eol: None,
            security: false,
            macos: None,
            linux: None,
            download: Some(Download {
                url: format!("https://example.test/{latest}.zip"),
                size: Some(1),
                checksum: Checksum { algo: "sha256".into(), value: "00".into() },
                subdir: None,
                file: None,
            }),
        }
    }

    fn component(id: &str, lines: Vec<CatalogLine>) -> CatalogComponent {
        CatalogComponent { id: id.into(), name: id.into(), lines }
    }

    fn day(date: &str) -> i64 {
        parse_date(date).unwrap()
    }

    /// The bundled catalog with a Linux build added to Apache's first line.
    fn catalog_with_linux_apache() -> Catalog {
        let mut v: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        let apache = v["components"].as_array_mut().unwrap().iter_mut().find(|c| c["id"] == "apache").unwrap();
        apache["lines"][0]["linux"] = serde_json::json!({ "x86_64": {
            "url": "https://x/apache-2.4.71-linux-x86_64.tar.xz", "size": 1,
            "checksum": { "algo": "sha256", "value": "ab" } } });
        serde_json::from_value(v).unwrap()
    }

    fn apache_download(c: &Catalog) -> Option<String> {
        let apache = c.components.iter().find(|c| c.id == "apache").unwrap();
        apache.lines[0].download.as_ref().map(|d| d.url.clone())
    }

    // Linux builds are x86_64 only: on an ARM runner (the Apple Silicon check) there is none.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn on_linux_lines_take_their_linux_build() {
        let c = for_os(catalog_with_linux_apache(), TargetOs::Linux);
        assert_eq!(apache_download(&c).as_deref(), Some("https://x/apache-2.4.71-linux-x86_64.tar.xz"));
    }

    #[test]
    fn on_linux_lines_without_a_linux_build_have_no_download() {
        // PHP without any Linux block, whatever the bundled catalog ships.
        let mut v: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        let php = v["components"].as_array_mut().unwrap().iter_mut().find(|c| c["id"] == "php").unwrap();
        for line in php["lines"].as_array_mut().unwrap() {
            line.as_object_mut().unwrap().remove("linux");
        }
        let c = for_os(serde_json::from_value(v).unwrap(), TargetOs::Linux);
        let php = c.components.iter().find(|c| c.id == "php").unwrap();
        assert!(php.lines.iter().all(|l| l.download.is_none()));
        assert!(c.tools.mariadb.is_none());
    }

    #[test]
    fn on_mac_and_windows_the_linux_block_is_ignored() {
        let mac = apache_download(&for_os(catalog_with_linux_apache(), TargetOs::Mac)).unwrap();
        assert!(mac.contains("macos"), "{mac}");
        let win = apache_download(&for_os(catalog_with_linux_apache(), TargetOs::Windows)).unwrap();
        assert!(win.contains("apachelounge"), "{win}");
    }

    #[test]
    fn compares_macos_versions() {
        assert!(macos_at_least("14.6.1", "13.5"));
        assert!(macos_at_least("13.5", "13.5"));
        assert!(!macos_at_least("13.4.1", "13.5"));
        assert!(!macos_at_least("12.7", "13"));
        assert!(!macos_at_least("0", "13"));
    }

    #[test]
    fn parses_dates() {
        assert_eq!(parse_date("1970-01-01"), Some(0));
        assert_eq!(parse_date("2000-03-01"), Some(11_017));
        assert_eq!(day("2026-10-30") - day("2026-10-01"), 29);
        assert_eq!(parse_date("2026-13-01"), None);
        assert_eq!(parse_date("soon"), None);
    }

    #[test]
    fn php_waits_before_recommending_a_new_line() {
        let php = component(
            "php",
            vec![line("8.6", "8.6.0", "2026-10-01"), line("8.5", "8.5.12", "2025-11-20")],
        );
        let c = component_choices(&php, day("2026-10-30"));
        assert_eq!(c.recommended.as_deref(), Some("8.5.12"));
        assert_eq!(c.versions[0].labels, vec![Label::Latest]);
        assert_eq!(c.versions[1].labels, vec![Label::Recommended]);

        // 90 days later the new line becomes the recommendation.
        let c = component_choices(&php, day("2026-12-30"));
        assert_eq!(c.recommended.as_deref(), Some("8.6.0"));
    }

    #[test]
    fn free_php_is_the_newest_83_patch_even_when_newer_lines_are_recommended() {
        let php = component("php", vec![line("8.6", "8.6.0", "2026-10-01"), line("8.5", "8.5.13", "2025-11-20"), line("8.3", "8.3.36", "2023-11-23")]);
        let today = day("2026-12-30");
        assert_eq!(component_choices(&php, today).recommended.as_deref(), Some("8.6.0"));
        assert_eq!(free_php(&php, today).as_deref(), Some("8.3.36"));
    }

    #[test]
    fn free_php_falls_back_when_83_has_no_download() {
        let mut v83 = line("8.3", "8.3.36", "2023-11-23");
        v83.download = None;
        let php = component("php", vec![line("8.6", "8.6.0", "2026-10-01"), v83]);
        let today = day("2026-12-30");
        assert_eq!(free_php(&php, today), component_choices(&php, today).recommended);
    }

    #[test]
    fn node_recommends_lts_including_lines_that_just_became_lts() {
        let mut v26 = line("26", "26.13.0", "2026-05-05");
        v26.lts_from = Some("2026-10-28".into());
        let mut v24 = line("24", "24.22.2", "2025-05-06");
        v24.lts_from = Some("2025-10-28".into());
        let node = component("node", vec![line("27", "27.0.0", "2026-10-20"), v26, v24]);

        let before = component_choices(&node, day("2026-10-27"));
        assert_eq!(before.recommended.as_deref(), Some("24.22.2"));
        assert_eq!(before.versions[0].note.as_deref(), Some("Short-lived Current release"));

        let after = component_choices(&node, day("2026-10-30"));
        assert_eq!(after.recommended.as_deref(), Some("26.13.0"));
        assert_eq!(after.versions[1].labels, vec![Label::Recommended, Label::Lts]);
    }

    #[test]
    fn hides_ended_lines_and_flags_ending_soon() {
        let mut old = line("8.2", "8.2.35", "2022-12-08");
        old.eol = Some("2026-12-31".into());
        old.support_end = Some("2024-12-31".into());
        old.security = true;
        let mut gone = line("8.1", "8.1.34", "2021-11-25");
        gone.eol = Some("2025-12-31".into());
        let php = component("php", vec![old, gone]);

        let c = component_choices(&php, day("2026-10-30"));
        assert_eq!(c.versions.len(), 1);
        let v = &c.versions[0];
        assert!(v.labels.contains(&Label::SecurityFix));
        assert!(v.labels.contains(&Label::EndsSoon));
        assert_eq!(v.note.as_deref(), Some("Security fixes only"));
    }

    #[test]
    fn nginx_prefers_stable_even_line() {
        let nginx = component(
            "nginx",
            vec![line("1.31", "1.31.8", "2026-05-13"), line("1.30", "1.30.6", "2026-04-14")],
        );
        let c = component_choices(&nginx, day("2026-10-30"));
        assert_eq!(c.recommended.as_deref(), Some("1.30.6"));
        assert_eq!(c.versions[0].note.as_deref(), Some("Mainline (newest features)"));
    }

    #[test]
    fn mysql_recommends_lts_over_innovation() {
        let mut lts = line("9.7", "9.7.4", "2026-04-21");
        lts.lts = true;
        let mysql = component("mysql", vec![line("26.10", "26.10.0", "2026-10-20"), lts]);
        let c = component_choices(&mysql, day("2026-10-30"));
        assert_eq!(c.recommended.as_deref(), Some("9.7.4"));
        assert_eq!(c.versions[0].note.as_deref(), Some("Innovation release, short support"));
    }

    #[test]
    fn skips_lines_without_a_windows_download() {
        let mut fresh = line("9.8", "9.8.0", "2026-10-01");
        fresh.lts = true;
        fresh.download = None;
        let mut lts = line("9.7", "9.7.4", "2026-04-21");
        lts.lts = true;
        let mysql = component("mysql", vec![fresh, lts]);
        let c = component_choices(&mysql, day("2026-10-30"));
        assert_eq!(c.recommended.as_deref(), Some("9.7.4"));
        assert!(!c.versions[0].downloadable);
    }

    // Uses Windows paths (C:\..., .exe); macOS behaviour is covered by the Mac check run.

    #[cfg(windows)]

    #[test]
    fn finds_downloads_by_exact_version() {
        let catalog = bundled();
        let php = &catalog.components.iter().find(|c| c.id == "php").unwrap().lines[0];
        assert!(catalog.download_for("php", &php.latest).is_some());
        assert!(catalog.download_for("php", "0.0.1").is_none());
        assert!(catalog.download_for("composer", &catalog.tools.composer.version).is_some());
        assert!(catalog.download_for("nope", "1.0").is_none());
    }

    // Uses Windows paths (C:\..., .exe); macOS behaviour is covered by the Mac check run.

    #[cfg(windows)]

    #[test]
    fn bundled_catalog_has_a_recommendation_for_every_component() {
        let all = choices(&bundled(), today());
        for c in &all.components {
            assert!(c.recommended.is_some(), "{} has no recommendation", c.id);
        }
    }

    /// Writes the browser-preview data used when the UI runs outside the desktop app:
    /// `cargo test write_preview_choices -- --ignored`
    #[test]
    #[ignore]
    fn write_preview_choices() {
        let all = choices(&bundled(), today());
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/preview-choices.json");
        std::fs::write(path, serde_json::to_string_pretty(&all).unwrap() + "\n").unwrap();
    }
}
