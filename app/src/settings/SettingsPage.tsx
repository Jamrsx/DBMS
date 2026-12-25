import { useCallback, useEffect, useState } from "react";
import { isLinux, isMac } from "../lib/os";
import { FixedLinkCard } from "./FixedLinkCard";
import { CHAPTERS, showGuide } from "../components/Tour";
import { WHATS_NEW } from "../components/whatsNew";
import {
  CheckCircle2,
  CircleArrowUp,
  DatabaseBackup,
  Download,
  Globe,
  GraduationCap,
  LoaderCircle,
  RefreshCw,
  RotateCw,
  Share2,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal, KeyRound } from "lucide-react";
import { SETTINGS_SECTIONS, type SettingsSection } from "../lib/settingsNav";
import { storageKey } from "../lib/practice";
import { getHttps, setHttps, trustHttps, type HttpsInfo } from "../lib/https";
import { formatWhen, getAutoBackup, setAutoBackup, type AutoBackup, setAutoBackupCopy } from "../lib/backups";
import { Nex, type NexState } from "../components/Nex";
import { nexCelebrate } from "../lib/nex";
import { CHANGELOG, type Release } from "../lib/changelog";
import { StartupToggle } from "../components/StartupToggle";
import {
  getAppSettings,
  restartApp,
  savePorts,
  setStartServicesOnLaunch,
  switchWebServer,
  type AppSettings,
} from "../lib/appsettings";
import { LicenseCard } from "./LicenseCard";
import { uninstallApp, uninstallInfo, type UninstallInfo } from "../lib/uninstall";
import { autoUpdateOn, checkUpdates, installUpdates, setAutoUpdate, useUpdates } from "../lib/updates";

const SECTION_INFO: Record<SettingsSection, { label: string; lede: string; Icon: typeof Globe }> = {
  general: { label: "General", lede: "How NexDB starts, and where it keeps things.", Icon: SlidersHorizontal },
  web: {
    label: "Web server and ports",
    lede: "Which server runs your sites, the ports it uses, and HTTPS.",
    Icon: Globe,
  },
  sharing: { label: "Sharing", lede: "Public links that keep the same address.", Icon: Share2 },
  backups: { label: "Backups", lede: "Automatic backups of all your databases.", Icon: DatabaseBackup },
  updates: { label: "Updates", lede: "New versions of NexDB, and what each one brought.", Icon: CircleArrowUp },
  license: { label: "License", lede: "Your NexDB license, and moving it to another PC.", Icon: KeyRound },
  tutorial: { label: "Tutorial", lede: "Nex shows you around, all of NexDB or one part.", Icon: GraduationCap },
};

const SECTION_KEY = "nexdb.settingsSection";

function savedSection(): SettingsSection {
  try {
    const s = localStorage.getItem(storageKey(SECTION_KEY)) as SettingsSection | null;
    return s && SETTINGS_SECTIONS.includes(s) ? s : "general";
  } catch {
    return "general";
  }
}

/**
 * Settings, in six parts listed on the left. One part shows at a time, so each stays short;
 * NexDB remembers the last one you opened.
 */
export function SettingsPage({ active }: { active: boolean }) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [section, setSection] = useState<SettingsSection>(savedSection);
  const { state: update } = useUpdates();

  const load = useCallback(() => {
    getAppSettings()
      .then((s) => {
        setSettings(s);
        setError(null);
      })
      .catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    if (active) load();
  }, [active, load]);

  useEffect(() => {
    try {
      localStorage.setItem(storageKey(SECTION_KEY), section);
    } catch {
      // Opens on General next time instead.
    }
  }, [section]);

  // Nex's tours open the part they're about.
  useEffect(() => {
    const open = (e: Event) => setSection((e as CustomEvent<SettingsSection>).detail);
    window.addEventListener("nexdb:settings-section", open);
    return () => window.removeEventListener("nexdb:settings-section", open);
  }, []);

  const info = SECTION_INFO[section];
  const show = (id: SettingsSection) => section === id;
  return (
    <main className="panel">
      <header className="panel-head dash-head">
        <div>
          <h1>Settings</h1>
          <p className="dash-summary">{info.lede}</p>
        </div>
      </header>

      <div className="panel-body dash-body settings settings-split">
        <nav className="set-nav" aria-label="Parts of Settings" data-guide="settings-nav">
          {SETTINGS_SECTIONS.map((id) => {
            const { label, Icon } = SECTION_INFO[id];
            return (
              <button
                key={id}
                type="button"
                className={show(id) ? "set-nav-item current" : "set-nav-item"}
                aria-current={show(id) ? "true" : undefined}
                data-guide={`settings-${id}`}
                onClick={() => setSection(id)}
              >
                <Icon size={15} strokeWidth={2} aria-hidden="true" />
                <span>{label}</span>
                {id === "updates" && update.kind === "available" && (
                  <span className="nav-dot" title="A new NexDB is ready">
                    <span className="visually-hidden">, a new NexDB is ready</span>
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <section className="set-content" aria-label={info.label} key={section}>
          <h2 className="set-content-title">{info.label}</h2>
          {error && (
            <div className="error-box" role="alert">
              <p>{error}</p>
            </div>
          )}
          {settings && (
            <>
              {show("general") && (
                <>
                  <StartupCard settings={settings} onChanged={load} />
                  <FoldersCard settings={settings} />
                </>
              )}
              {show("web") && (
                <>
                  <WebServerCard settings={settings} onChanged={load} />
                  <PortsCard settings={settings} onSaved={load} />
                  <HttpsCard active={active} />
                </>
              )}
              {show("sharing") && <FixedLinkCard active={active} />}
              {show("backups") && <AutoBackupCard active={active} />}
              {show("updates") && (
                <>
                  <UpdatesCard version={settings.app_version} />
                  <WhatsNewCard version={settings.app_version} />
                  <UninstallCard />
                </>
              )}
              {show("license") && <LicenseCard />}
              {show("tutorial") && <TutorialCard />}
            </>
          )}
        </section>
      </div>
    </main>
  );
}

function Card({ title, lede, children }: { title: string; lede?: string; children: React.ReactNode }) {
  return (
    <section className="set-card">
      <h2>{title}</h2>
      {lede && <p className="set-lede">{lede}</p>}
      {children}
    </section>
  );
}

function AutoBackupCard({ active }: { active: boolean }) {
  const [info, setInfo] = useState<AutoBackup | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    getAutoBackup()
      .then(setInfo)
      .catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    if (active) load();
  }, [active, load]);

  async function save(schedule: AutoBackup["schedule"], keep: number) {
    setError(null);
    try {
      await setAutoBackup(schedule, keep);
    } catch (e) {
      setError(String(e));
    }
    load();
  }

  async function pickCopy(pick: boolean) {
    setError(null);
    try {
      await setAutoBackupCopy(pick);
    } catch (e) {
      if (String(e) !== "CANCELLED") setError(String(e));
    }
    load();
  }

  if (!info) return null;
  const on = info.schedule !== "off";
  return (
    <Card
      title="Automatic backups"
      lede="NexDB backs up all your databases on a schedule while it's open, into the same backups folder as the ones you make."
    >
      <div className="set-rows">
        <div className="set-auto">
          <label className="field">
            <span className="field-label">Back up</span>
            <select
              className="input"
              value={info.schedule}
              onChange={(e) => void save(e.target.value as AutoBackup["schedule"], info.keep)}
            >
              <option value="off">Never</option>
              <option value="daily">Every day</option>
              <option value="weekly">Every week</option>
            </select>
          </label>
          <label className="field">
            <span className="field-label">Keep the newest</span>
            <input
              className="input input-short"
              type="number"
              min={1}
              max={90}
              value={info.keep}
              disabled={!on}
              onChange={(e) => setInfo({ ...info, keep: Number(e.target.value) || 1 })}
              onBlur={() => void save(info.schedule, info.keep)}
            />
          </label>
        </div>
        {on && (
          <p className="field-hint">
            Older automatic backups of each database are deleted once there are more than {info.keep}. Backups you make
            yourself are never deleted.
          </p>
        )}
        {on && (
          <p className={info.problem ? "field-warn" : "field-hint"} role="status">
            {info.problem
              ? info.problem
              : info.last_ok
                ? `Last automatic backup: ${formatWhen(info.last_ok)} (${info.last_count} ${info.last_count === 1 ? "database" : "databases"}).`
                : "The first automatic backup runs within a few minutes while MySQL is running."}
          </p>
        )}
        {on && (
          <div className="set-copy" data-guide="backup-copy">
            <span className="field-label">Also keep a copy in</span>
            {info.copy_to ? (
              <>
                <code>{info.copy_to}\NexDB backups</code>
                <span className="set-copy-actions">
                  <button className="btn btn-small" onClick={() => void pickCopy(true)}>
                    Change…
                  </button>
                  <button className="btn btn-small btn-quiet" onClick={() => void pickCopy(false)}>
                    Stop copying
                  </button>
                </span>
                <p className={info.copy_problem ? "field-warn" : "field-hint"} role="status">
                  {info.copy_problem
                    ? info.copy_problem
                    : info.last_copied
                      ? `Copies up to date: ${formatWhen(info.last_copied)}. The same ${info.keep} newest are kept there.`
                      : "Copied after the next automatic backup."}
                </p>
              </>
            ) : (
              <>
                <button className="btn btn-small" data-guide="backup-copy-pick" onClick={() => void pickCopy(true)}>
                  Choose a folder or USB drive…
                </button>
                <p className="field-hint">
                  A second copy on another drive keeps your databases safe if this one fails. If the drive is unplugged,
                  NexDB copies the backups the next time it's there.
                </p>
              </>
            )}
          </div>
        )}
        {error && (
          <p className="field-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </Card>
  );
}

function HttpsCard({ active }: { active: boolean }) {
  const [info, setInfo] = useState<HttpsInfo | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    getHttps()
      .then(setInfo)
      .catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    if (active) load();
  }, [active, load]);

  async function act(label: string, work: () => Promise<unknown>) {
    setBusy(label);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  if (!info) return null;
  const port = info.port === 443 ? "" : `:${info.port}`;
  return (
    <Card title="HTTPS" lede="Open localhost and your .test sites with https://, the way they run on a real server.">
      <div className="set-rows">
        <div className="set-row">
          <label className="set-check">
            <input
              type="checkbox"
              checked={info.enabled}
              disabled={!!busy || !info.web_server}
              onChange={(e) => {
                const on = e.target.checked;
                void act(on ? "Turning HTTPS on…" : "Turning HTTPS off…", () => setHttps(on));
              }}
            />
            <span>Serve my sites over HTTPS too</span>
          </label>
          <p className="field-hint">
            {info.web_server
              ? `Uses port ${info.port}. Sites keep working over http:// as well. The web server restarts if it's running.`
              : "HTTPS needs a web server. Install Apache or nginx on the Versions page first."}
          </p>
        </div>

        {info.enabled && (
          <div className={info.trusted ? "set-trust ok" : "set-trust"}>
            {info.trusted ? <ShieldCheck size={18} aria-hidden="true" /> : <ShieldAlert size={18} aria-hidden="true" />}
            <div>
              <p className="set-trust-title">
                {info.trusted ? "Windows trusts NexDB's certificate" : "Windows doesn't trust NexDB's certificate yet"}
              </p>
              <p className="field-hint">
                {info.trusted
                  ? `Browsers open https://localhost${port} and https://yourproject.test${port} without a warning.`
                  : "Until you trust it, browsers warn that the connection isn't private. The certificate only works for .test and localhost addresses, never for real websites."}
              </p>
            </div>
            {!info.trusted && (
              <button
                className="btn"
                disabled={!!busy}
                onClick={() =>
                  void act("Waiting for Windows…", async () => {
                    if (await trustHttps()) nexCelebrate("Windows trusts your sites now. Enjoy the padlock!");
                  })
                }
              >
                Trust certificate…
              </button>
            )}
          </div>
        )}

        {busy && (
          <p className="row-status" role="status">
            <LoaderCircle size={13} className="status-spin" aria-hidden="true" /> {busy}
            {busy.startsWith("Waiting") && " Windows asks you to confirm."}
          </p>
        )}
        {error && (
          <p className="field-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </Card>
  );
}

const WEB_SERVERS = [
  {
    id: "apache",
    name: "Apache",
    about: "Reads each project's .htaccess file. The usual choice for WordPress and older PHP apps.",
  },
  { id: "nginx", name: "nginx", about: "Lighter and fast. Laravel works out of the box; .htaccess files are ignored." },
] as const;

/** Apache or nginx for localhost and the .test sites. */
function WebServerCard({ settings, onChanged }: { settings: AppSettings; onChanged: () => void }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const installed = settings.web_servers_installed;
  if (!settings.web_server && installed.length === 0) return null;

  async function choose(id: string) {
    setBusy(id);
    setError(null);
    try {
      await switchWebServer(id);
      nexCelebrate(`${id === "nginx" ? "nginx" : "Apache"} is serving your sites now.`);
      onChanged();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(null);
    }
  }

  return (
    <Card
      title="Web server"
      lede="Which server opens localhost and your .test sites. Projects, phpMyAdmin, HTTPS and PHP per project work with both."
    >
      <div className="set-rows" role="radiogroup" aria-label="Web server">
        {WEB_SERVERS.map((w) => {
          const has = installed.includes(w.id);
          return (
            <div className="set-row" key={w.id}>
              <label className="set-check">
                <input
                  type="radio"
                  name="web-server"
                  checked={settings.web_server === w.id}
                  disabled={!has || busy !== null}
                  onChange={() => void choose(w.id)}
                />
                <span>
                  {w.name}
                  {busy === w.id && " · switching…"}
                </span>
              </label>
              <p className="field-hint">{has ? w.about : `${w.about} Install it on the Versions page to use it.`}</p>
            </div>
          );
        })}
      </div>
      {error && (
        <p className="field-error" role="alert">
          {error}
        </p>
      )}
    </Card>
  );
}

function StartupCard({ settings, onChanged }: { settings: AppSettings; onChanged: () => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <Card title="Startup">
      <div className="set-rows">
        <div className="set-row">
          <StartupToggle />
          <p className="field-hint">NexDB opens quietly in the notification area when you sign in to Windows.</p>
        </div>
        <div className="set-row">
          <label className="set-check">
            <input
              type="checkbox"
              checked={settings.start_services_on_launch}
              disabled={busy}
              onChange={async (e) => {
                setBusy(true);
                setError(null);
                try {
                  await setStartServicesOnLaunch(e.target.checked);
                  onChanged();
                } catch (err) {
                  setError(String(err));
                } finally {
                  setBusy(false);
                }
              }}
            />
            <span>Start all services when NexDB opens</span>
          </label>
          <p className="field-hint">Apache, PHP and MySQL start by themselves, so your sites are ready right away.</p>
          {error && (
            <p className="field-error" role="alert">
              {error}
            </p>
          )}
        </div>
      </div>
    </Card>
  );
}

export function PortsCard({ settings, onSaved }: { settings: AppSettings; onSaved: () => void }) {
  const [apache, setApache] = useState(String(settings.apache_port ?? ""));
  const [php, setPhp] = useState(String(settings.php_port));
  const [mysql, setMysql] = useState(String(settings.mysql_port ?? ""));
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  const num = (v: string) => (/^\d{1,5}$/.test(v) && +v >= 1 && +v <= 65535 ? +v : null);
  const fields = [
    settings.apache_port !== null && {
      label: settings.web_server === "nginx" ? "Web server (nginx)" : "Web server (Apache)",
      value: apache,
      set: setApache,
      hint: "Your sites open at localhost on this port. 80 means no number is needed in the address.",
    },
    { label: "PHP", value: php, set: setPhp, hint: "Used only inside NexDB, between the web server and PHP." },
    settings.mysql_port !== null && {
      label: "MySQL",
      value: mysql,
      set: setMysql,
      hint: "Apps and phpMyAdmin connect to MySQL on this port. 3306 is the usual one.",
    },
  ].filter(Boolean) as { label: string; value: string; set: (v: string) => void; hint: string }[];

  const invalid = fields.find((f) => num(f.value) === null);
  const changed =
    apache !== String(settings.apache_port ?? "") ||
    php !== String(settings.php_port) ||
    mysql !== String(settings.mysql_port ?? "");

  async function save() {
    setBusy(true);
    setMessage(null);
    try {
      await savePorts(
        settings.apache_port === null ? null : num(apache),
        num(php)!,
        settings.mysql_port === null ? null : num(mysql),
      );
      setMessage({ ok: true, text: "Saved. Any services that were running have restarted on the new ports." });
      onSaved();
    } catch (err) {
      setMessage({ ok: false, text: String(err) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card
      title="Ports"
      lede="Change a port when another program already uses it. Running services restart when you save."
    >
      <div className="set-ports">
        {fields.map((f) => (
          <label key={f.label} className="field">
            <span className="field-label">{f.label}</span>
            <input
              className="input"
              inputMode="numeric"
              value={f.value}
              onChange={(e) => f.set(e.target.value.trim())}
              aria-invalid={num(f.value) === null}
            />
            <span className={num(f.value) === null ? "field-error" : "field-hint"}>
              {num(f.value) === null ? "Use a number from 1 to 65535." : f.hint}
            </span>
          </label>
        ))}
      </div>
      <div className="set-actions">
        <button className="btn btn-primary" disabled={!changed || !!invalid || busy} onClick={save}>
          {busy ? "Saving and restarting…" : "Save ports"}
        </button>
        {changed && !busy && (
          <button
            className="btn"
            onClick={() => {
              setApache(String(settings.apache_port ?? ""));
              setPhp(String(settings.php_port));
              setMysql(String(settings.mysql_port ?? ""));
              setMessage(null);
            }}
          >
            Undo changes
          </button>
        )}
        {message && (
          <p className={message.ok ? "set-ok" : "field-error"} role={message.ok ? "status" : "alert"}>
            {message.text}
          </p>
        )}
      </div>
    </Card>
  );
}

function FoldersCard({ settings }: { settings: AppSettings }) {
  return (
    <Card title="Folders">
      <dl className="set-paths">
        <dt>NexDB is installed in</dt>
        <dd>
          <code>{settings.install_root}</code>
        </dd>
        <dt>Your projects live in</dt>
        <dd>
          <code>{settings.www_dir}</code>
        </dd>
      </dl>
    </Card>
  );
}

/** Nex's mood for each update state. */
const UPDATE_MOOD: Record<string, NexState> = {
  idle: "idle",
  checking: "thinking",
  current: "success",
  available: "hello",
  downloading: "loading",
  ready: "success",
  error: "error",
};

/** What this version brought, with earlier versions one click away. */
function WhatsNewCard({ version }: { version: string }) {
  const [more, setMore] = useState(false);
  const at = Math.max(
    0,
    CHANGELOG.findIndex((r) => r.version === version),
  );
  const shown = CHANGELOG.slice(at);
  const [latest, ...earlier] = shown;
  if (!latest) return null;
  const release = (r: Release) => (
    <div key={r.version} className="whatsnew-release">
      <p className="whatsnew-title">
        <span className="kind">{r.version}</span> {r.title}
      </p>
      <ul>
        {r.changes.map((c) => (
          <li key={c}>{c}</li>
        ))}
      </ul>
    </div>
  );
  return (
    <Card title="What's new" lede={`What NexDB ${latest.version} brought.`}>
      <div className="whatsnew">
        {release(latest)}
        {earlier.length > 0 && (
          <button
            className="btn btn-small btn-quiet whatsnew-more"
            onClick={() => setMore((m) => !m)}
            aria-expanded={more}
          >
            {more ? "Hide earlier versions" : `Earlier versions (${earlier.length})`}
          </button>
        )}
        {more && earlier.map(release)}
      </div>
    </Card>
  );
}

/**
 * Uninstall NexDB, at the end of Settings → Updates. Keeping the NexDB folder (projects,
 * databases) is the default; deleting it asks once more. Windows hands over to NexDB's own
 * uninstaller; a Mac has none, so NexDB undoes what it added and moves itself to the Trash.
 */
export function UninstallCard() {
  const [info, setInfo] = useState<UninstallInfo | null>(null);
  const [open, setOpen] = useState(false);
  const [deleteFolder, setDeleteFolder] = useState(false);
  const [sure, setSure] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problems, setProblems] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  async function start() {
    setOpen(true);
    setError(null);
    setInfo(await uninstallInfo().catch(() => null));
  }

  async function uninstall() {
    setBusy(true);
    setError(null);
    try {
      setProblems(await uninstallApp((isMac || isLinux) && deleteFolder));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
  const holds = info?.root
    ? info.projects_inside
      ? `your ${plural(info.projects, "project")} and ${plural(info.databases, "database")}`
      : `your ${plural(info.databases, "database")} (projects in ${info.www} stay either way)`
    : "";

  return (
    <Card title="Uninstall NexDB" lede="Removes NexDB from this computer. Your projects and databases are kept unless you choose otherwise.">
      {!open ? (
        <button className="btn btn-small" data-guide="uninstall" onClick={() => void start()}>
          Uninstall NexDB…
        </button>
      ) : !isMac && !isLinux ? (
        <div className="danger-zone">
          <p>NexDB's uninstaller opens and NexDB closes. It asks whether to keep the NexDB folder (keeping it is the default).</p>
          <div className="set-row-actions">
            <button className="btn btn-small btn-danger" disabled={busy} onClick={() => void uninstall()}>
              Open the uninstaller
            </button>
            <button className="btn btn-small" disabled={busy} onClick={() => setOpen(false)}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <div className="danger-zone">
          {isLinux ? (
            <p>
              NexDB stops its servers and removes what it added to this computer: Open at login, the .test addresses in
              /etc/hosts, the ports 80 and 443 setting, its HTTPS certificate, the PHP picked for other terminals, its
              settings and the app itself. Linux asks for your password once. If you cancel, nothing is removed.
            </p>
          ) : (
          <p>
            NexDB stops its servers and removes what it added to this Mac: Open at login, the .test addresses in
            /etc/hosts, its HTTPS certificate, the PHP picked for other terminals and its settings. Then NexDB.app goes to
            the Trash. macOS asks for your password once, for the addresses.
          </p>
          )}
          {info?.root && (
            <label className="check-row">
              <input
                type="checkbox"
                checked={deleteFolder}
                disabled={busy}
                onChange={(e) => {
                  setDeleteFolder(e.target.checked);
                  setSure(false);
                }}
              />
              <span>
                Also delete the NexDB folder, <code>{info.root}</code>: {holds}, and the versions NexDB installed.
              </span>
            </label>
          )}
          {deleteFolder && (
            <label className="check-row">
              <input type="checkbox" checked={sure} disabled={busy} onChange={(e) => setSure(e.target.checked)} />
              <span>I understand the folder is deleted for good; it can't be brought back.</span>
            </label>
          )}
          <div className="set-row-actions">
            <button
              className="btn btn-small btn-danger"
              disabled={busy || (deleteFolder && !sure)}
              data-working={busy || undefined}
              onClick={() => void uninstall()}
            >
              {busy ? "Uninstalling…" : deleteFolder ? "Uninstall and delete the folder" : "Uninstall, keep the folder"}
            </button>
            <button className="btn btn-small" disabled={busy} onClick={() => setOpen(false)}>
              Cancel
            </button>
          </div>
          {problems.length > 0 && (
            <div className="field-warn" role="alert">
              <p>NexDB is uninstalled except for these; you can do them by hand:</p>
              <ul>
                {problems.map((p) => (
                  <li key={p}>{p}</li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
      {error && (
        <p className="field-error" role="alert">
          {error}
        </p>
      )}
    </Card>
  );
}

function UpdatesCard({ version }: { version: string }) {
  const { state } = useUpdates();
  const auto = autoUpdateOn();
  const check = () => void checkUpdates();
  const install = () => void installUpdates();

  return (
    <Card title="NexDB updates" lede={`You have NexDB ${version}.`}>
      <div className="set-update-row">
        <Nex state={UPDATE_MOOD[state.kind]} size={64} />
        <div className="set-update" aria-live="polite">
          {state.kind === "idle" && (
            <button className="btn" onClick={check}>
              <RefreshCw size={14} aria-hidden="true" /> Check for updates
            </button>
          )}
          {state.kind === "checking" && <p className="field-hint">Checking for a newer NexDB…</p>}
          {state.kind === "current" && (
            <>
              <p className="set-ok">
                <CheckCircle2 size={15} aria-hidden="true" /> You have the latest NexDB.
              </p>
              <button className="btn btn-small" onClick={check}>
                Check again
              </button>
            </>
          )}
          {state.kind === "available" && (
            <div className="set-available">
              <p>
                <strong>NexDB {state.version} is available.</strong> It downloads and installs here; you don't need a
                browser.
              </p>
              {state.notes && <p className="set-notes">{state.notes}</p>}
              <button className="btn btn-primary" onClick={install}>
                <Download size={14} aria-hidden="true" /> Download and install
              </button>
            </div>
          )}
          {state.kind === "downloading" && (
            <div className="set-progress">
              <p className="field-hint">
                Downloading the update{state.percent === null ? "…" : ` · ${state.percent}%`}
              </p>
              <div
                className="bar"
                role="progressbar"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={state.percent ?? undefined}
              >
                <span className="bar-fill" style={{ width: `${state.percent ?? 30}%` }} />
              </div>
            </div>
          )}
          {state.kind === "ready" && (
            <div className="set-available">
              <p>
                <strong>The update is installed.</strong> Restart NexDB to start using it. Your services start again if
                you chose that above.
              </p>
              <button className="btn btn-primary" onClick={() => void restartApp()}>
                <RotateCw size={14} aria-hidden="true" /> Restart NexDB
              </button>
            </div>
          )}
          {state.kind === "error" && (
            <>
              <p className="field-error" role="alert">
                {state.message}
              </p>
              <button className="btn btn-small" onClick={check}>
                Try again
              </button>
            </>
          )}
        </div>
      </div>
      <div className="set-row set-auto-update">
        <label className="set-check">
          <input type="checkbox" checked={auto} onChange={(e) => setAutoUpdate(e.target.checked)} />
          <span>Install a skipped update the next time NexDB opens</span>
        </label>
        <p className="field-hint">
          If you close NexDB without updating, it installs the update as it opens next time, then restarts by itself.
        </p>
      </div>
    </Card>
  );
}

/** Replays Nex's tutorial, whole or one part. */
function TutorialCard() {
  return (
    <Card title="Tutorial" lede="Nex walks you through NexDB and lets you try each part. Pick where to start.">
      <div className="set-row-actions">
        <button className="btn btn-primary btn-small" onClick={() => showGuide()}>
          Start from the beginning
        </button>
        <span className="field-hint">
          Ctrl+K searches everything. Ctrl+1 to Ctrl+9 and Ctrl+0 open the sidebar's pages. Ctrl+` opens a new terminal.
        </span>
      </div>
      <div className="guide-chapters" role="group" aria-label="What's new">
        {WHATS_NEW.map((w) => (
          <button key={w.version} className="btn btn-small btn-primary" onClick={() => showGuide(w.chapter)}>
            What's new in {w.version}
          </button>
        ))}
        <span className="field-hint">Practice mode, on sample data: nothing on your PC changes.</span>
      </div>
      <div className="guide-chapters" role="group" aria-label="Replay one part">
        {CHAPTERS.slice(1).map((c) => (
          <button key={c} className="btn btn-small" onClick={() => showGuide(c)}>
            {c}
          </button>
        ))}
      </div>
    </Card>
  );
}
