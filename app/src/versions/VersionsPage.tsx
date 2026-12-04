import { COMPUTER, isLinux, isMac } from "../lib/os";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { AlertTriangle, ArrowUpCircle, CheckCircle2, CircleDashed, Download, LoaderCircle, SlidersHorizontal, Trash2 } from "lucide-react";
import { PhpSettingsPanel } from "../components/PhpSettingsPanel";
import { CustomServicesCard } from "./CustomServicesCard";
import { MoreMenu } from "../components/MoreMenu";
import { createBackup } from "../lib/backups";
import { nexCelebrate } from "../lib/nex";
import { runTask, updateTask } from "../lib/tasks";
import {
  formatMb,
  installVersion,
  removeVersion,
  useVersion,
  versionsOverview,
  type Available,
  type ComponentVersions,
  type VersionLabel,
  type VersionsInfo,
} from "../lib/versions";

const LABEL_TEXT: Record<VersionLabel, string> = {
  recommended: "Recommended",
  latest: "Newest",
  lts: "Long-term support",
  "security-fix": "Security fix",
  "ends-soon": "Support ends soon",
};

type Action = "install" | "use" | "remove" | "update" | "reinstall";

/** Where a program stands, in one word, for the overview and each card's badge. */
type Status = "missing" | "update" | "ok" | "none";

function statusOf(c: ComponentVersions): Status {
  if (c.missing) return "missing";
  if (c.hint?.kind === "update") return "update";
  return c.active ? "ok" : "none";
}

const STATUS_TEXT: Record<Status, string> = {
  missing: "Missing",
  update: "Update ready",
  ok: "Up to date",
  none: "Not installed",
};

/** A coloured badge with an icon and a word, so it reads without relying on colour alone. */
function StatusBadge({ c }: { c: ComponentVersions }) {
  const status = statusOf(c);
  const Icon =
    status === "ok" ? CheckCircle2 : status === "update" ? ArrowUpCircle : status === "missing" ? AlertTriangle : CircleDashed;
  return (
    <span className={`ver-badge ver-badge-${status}`}>
      <Icon size={13} aria-hidden="true" />
      {status === "update" && c.hint ? (
        <>
          Update to <span className="ver-badge-num">{c.hint.version}</span>
        </>
      ) : (
        STATUS_TEXT[status]
      )}
    </span>
  );
}

type Filter = "all" | "attention" | "installed" | "not-installed";

const FILTERS: { id: Filter; label: string; test: (c: ComponentVersions) => boolean }[] = [
  { id: "all", label: "All", test: () => true },
  { id: "attention", label: "Needs attention", test: (c) => statusOf(c) === "update" || statusOf(c) === "missing" },
  { id: "installed", label: "Installed", test: (c) => !!c.active },
  { id: "not-installed", label: "Not installed", test: (c) => !c.active },
];

const SECTIONS: { kind: ComponentVersions["kind"]; title: string | null; lede?: string }[] = [
  { kind: "runtime", title: "Languages and servers" },
  { kind: "tool", title: "Tools" },
  { kind: "service", title: "Extra services", lede: "Optional helpers. Once installed they show on the Dashboard with the others." },
];

/** What is happening right now, so only one change runs at a time. */
type Busy = { id: string; version: string; what: "install" | "use" | "remove"; percent: number | null } | null;

export function VersionsPage({ active }: { active: boolean }) {
  const [info, setInfo] = useState<VersionsInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);
  const [busy, setBusy] = useState<Busy>(null);
  const [filter, setFilter] = useState<Filter>("all");

  const load = useCallback(() => {
    versionsOverview()
      .then((i) => {
        setInfo(i);
        setError(null);
      })
      .catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    if (active) load();
  }, [active, load]);

  async function run(c: ComponentVersions, version: string, what: Action) {
    setError(null);
    setDone(null);
    let note: string | null = null;
    const taskId = `version:${c.id}`;
    const title =
      what === "remove"
        ? `Remove ${c.name} ${version}`
        : what === "use"
          ? `Switch to ${c.name} ${version}`
          : `Install ${c.name} ${version}`;
    try {
      // A task, so the sidebar shows it while you're on another page.
      note = await runTask(taskId, title, null, async (update) => {
        let n: string | null = null;
        if (what === "install" || what === "update" || what === "reinstall") {
          setBusy({ id: c.id, version, what: "install", percent: 0 });
          update({ detail: "Downloading" });
          n = await installVersion(c.id, version, (percent) => {
            setBusy({ id: c.id, version, what: "install", percent });
            update({ percent });
          });
        }
        if (what === "use" || what === "update") {
          setBusy({ id: c.id, version, what: "use", percent: null });
          update({ detail: "Restarting services", percent: null });
          await useVersion(c.id, version);
        }
        if (what === "remove") {
          setBusy({ id: c.id, version, what: "remove", percent: null });
          await removeVersion(c.id, version);
        }
        return n;
      });
      const message =
        what === "reinstall"
          ? `${c.name} ${version} is back. ${c.kind === "tool" ? "It's ready to use in the Terminal." : "Press Start on the Dashboard to run it."}`
          : what === "install" && c.kind === "tool"
            ? `${c.name} ${version} is installed and ready to use in the Terminal.`
            : what === "install" && c.kind === "service"
              ? `${c.name} ${version} is installed and added to the Dashboard. Press Start there to run it.`
              : what === "install"
                ? `${c.name} ${version} is installed. Press "Use this" to switch to it.`
                : what === "remove"
                  ? `${c.name} ${version} was removed.`
                  : `${c.name} ${version} is now in use. Running services restarted with it.`;
      setDone(note ? `${message} ${note}` : message);
      updateTask(taskId, { message });
      if (what !== "remove") nexCelebrate(message);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  return (
    <main className="panel">
      <header className="panel-head dash-head">
        <div>
          <h1>Versions</h1>
          <p className="dash-summary">
            Install other versions side by side and choose which one NexDB uses.
            {info && ` Version list from ${info.catalog_date}; updating NexDB brings newer ones.`}
          </p>
        </div>
      </header>

      <div className="panel-body dash-body settings">
        {error && (
          <div className="error-box" role="alert">
            <p>{error}</p>
          </div>
        )}
        {done && (
          <p className="set-ok ver-done" role="status">
            {done}
          </p>
        )}
        {info && (
          <section className="ver-glance" data-guide="ver-glance" aria-label="All programs at a glance">
            <div className="ver-glance-head">
              <h2>At a glance</h2>
              <div className="ver-filter" role="group" aria-label="Show">
                {FILTERS.map((f) => {
                  const count = info.components.filter(f.test).length;
                  return (
                    <button
                      key={f.id}
                      type="button"
                      className="ver-filter-btn"
                      aria-pressed={filter === f.id}
                      disabled={count === 0 && f.id !== "all"}
                      onClick={() => setFilter(f.id)}
                    >
                      {f.label} <span className="ver-filter-count">{count}</span>
                    </button>
                  );
                })}
              </div>
            </div>
            <ul className="ver-glance-list">
              {info.components.filter(FILTERS.find((f) => f.id === filter)!.test).map((c) => (
                <li key={c.id}>
                  <a
                    href={`#ver-${c.id}`}
                    className="ver-glance-item"
                    onClick={(e) => {
                      e.preventDefault();
                      document.getElementById(`ver-${c.id}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
                    }}
                  >
                    <span className="ver-glance-name">
                      {c.name}
                      {c.active && <span className="ver-glance-ver">{c.active}</span>}
                    </span>
                    <StatusBadge c={c} />
                  </a>
                </li>
              ))}
            </ul>
          </section>
        )}
        {info &&
          SECTIONS.map((sec) => {
            const shown = info.components.filter((c) => c.kind === sec.kind && FILTERS.find((f) => f.id === filter)!.test(c));
            if (shown.length === 0) return null;
            return (
              <section key={sec.kind} className="ver-group" aria-label={sec.title ?? undefined}>
                <h2 className="ver-section">
                  {sec.title} <span className="ver-section-count">{shown.length}</span>
                </h2>
                {sec.lede && <p className="set-lede ver-section-lede">{sec.lede}</p>}
                {shown.map((c) => (
                  <ComponentCard key={c.id} c={c} busy={busy} onRun={run} />
                ))}
              </section>
            );
          })}
        {info && <CustomServicesCard active={active} />}
      </div>
    </main>
  );
}

function ComponentCard({
  c,
  busy,
  onRun,
}: {
  c: ComponentVersions;
  busy: Busy;
  onRun: (c: ComponentVersions, version: string, what: Action) => void;
}) {
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  // PHP only: the installed version whose extensions and settings are open.
  const [settingsFor, setSettingsFor] = useState<string | null>(null);
  const locked = busy !== null;
  const mine = busy?.id === c.id ? busy : null;
  const others = c.available.filter((a) => !a.installed);
  const hintInstalled = c.hint && c.installed.some((i) => i.version === c.hint!.version);
  const toolToInstall = c.kind !== "runtime" && !c.active ? c.available[0] : null;
  const [confirmSwitch, setConfirmSwitch] = useState<{ version: string; what: Action } | null>(null);
  // Switching MySQL asks first and offers a backup; everything else runs straight away.
  const ask = (version: string, what: Action) =>
    c.id === "mysql" && (what === "use" || what === "update")
      ? setConfirmSwitch({ version, what })
      : onRun(c, version, what);

  return (
    <section className="set-card ver-card" data-guide={`ver-${c.id}`} aria-labelledby={`ver-${c.id}`}>
      <div className="ver-head">
        <div className="ver-title">
          <h2 id={`ver-${c.id}`}>{c.name}</h2>
          <p className="set-lede ver-about">{c.about}</p>
        </div>
        <StatusBadge c={c} />
      </div>

      {c.missing && c.active && (
        <div className="ver-hint ver-hint-missing" role="alert">
          <AlertTriangle size={16} aria-hidden="true" />
          <p>
            <strong>
              {c.name} {c.active} is missing.
            </strong>{" "}
            Its files were deleted, so {c.kind === "tool" ? "the Terminal can't use it" : "it can't start"}. Reinstall
            it to fix this; your settings and projects are kept.
          </p>
          <button className="btn btn-primary" disabled={locked} onClick={() => onRun(c, c.active!, "reinstall")}>
            Reinstall {c.active}
          </button>
        </div>
      )}

      {toolToInstall && !mine && (
        <div className="ver-hint">
          <p>
            {c.name} {toolToInstall.version} isn't installed yet
            {toolToInstall.download_size ? ` (${formatMb(toolToInstall.download_size)} download)` : ""}.
          </p>
          <button
            className="btn btn-primary"
            disabled={locked}
            onClick={() => onRun(c, toolToInstall.version, "install")}
          >
            <Download size={14} aria-hidden="true" /> Install {c.name}
          </button>
        </div>
      )}

      {c.hint && (
        <div className={c.hint.kind === "update" ? "ver-hint ver-hint-update" : "ver-hint"}>
          <ArrowUpCircle size={16} aria-hidden="true" />
          <p>{c.hint.message}</p>
          {c.hint.kind === "update" && (
            <button
              className="btn btn-primary"
              disabled={locked}
              onClick={() => ask(c.hint!.version, hintInstalled ? "use" : "update")}
            >
              {hintInstalled ? `Use ${c.hint.version}` : `Update to ${c.hint.version}`}
            </button>
          )}
        </div>
      )}

      {confirmSwitch && (
        <SwitchConfirm
          name={c.name}
          version={confirmSwitch.version}
          onCancel={() => setConfirmSwitch(null)}
          onSwitch={() => {
            onRun(c, confirmSwitch.version, confirmSwitch.what);
            setConfirmSwitch(null);
          }}
        />
      )}

      {/* Progress shows in the row it is about; only a version in neither list shows it here. */}
      {mine &&
        !c.installed.some((i) => i.version === mine.version) &&
        !others.some((a) => a.version === mine.version) && <Progress name={c.name} busy={mine} />}

      {c.installed.length > 0 && (
        <h3 className="ver-sub">
          Installed on this {COMPUTER} <span className="ver-section-count">{c.installed.length}</span>
        </h3>
      )}
      {c.installed.length > 0 && (
        <ul className="ver-list ver-list-installed" aria-label={`Installed ${c.name} versions`}>
          {c.installed.map((i) => (
            <li key={i.version} className={i.active ? "ver-row ver-row-active" : "ver-row"}>
              <span className="ver-num">
                {i.version}
                {i.active && <span className="ver-tag">In use</span>}
              </span>
              {mine?.version === i.version ? (
                <Progress name={c.name} busy={mine} inline />
              ) : confirmRemove === i.version ? (
                <span className="ver-actions">
                  <span className="field-hint">
                    Remove {c.name} {i.version} from this {COMPUTER}?
                  </span>
                  <button className="btn btn-small" onClick={() => setConfirmRemove(null)}>
                    Keep it
                  </button>
                  <button
                    className="btn btn-small btn-danger"
                    disabled={locked}
                    onClick={() => {
                      setConfirmRemove(null);
                      onRun(c, i.version, "remove");
                    }}
                  >
                    Remove
                  </button>
                </span>
              ) : (
                <span className="ver-actions">
                  {!i.active && (
                    <button className="btn btn-small" disabled={locked} onClick={() => ask(i.version, "use")}>
                      Use this
                    </button>
                  )}
                  {/* One main action per version; settings and removing are under "⋯". */}
                  {(c.id === "php" || !i.active) && (
                    <MoreMenu
                      label={`More for ${c.name} ${i.version}`}
                      items={[
                        ...(c.id === "php"
                          ? [
                              {
                                label: "Extensions and settings",
                                icon: <SlidersHorizontal size={14} aria-hidden="true" />,
                                onSelect: () => setSettingsFor(settingsFor === i.version ? null : i.version),
                              },
                            ]
                          : []),
                        ...(!i.active
                          ? [
                              {
                                label: `Remove from this ${COMPUTER}…`,
                                icon: <Trash2 size={14} aria-hidden="true" />,
                                danger: true,
                                disabled: locked,
                                onSelect: () => setConfirmRemove(i.version),
                              },
                            ]
                          : []),
                      ]}
                    />
                  )}
                </span>
              )}
            </li>
          ))}
        </ul>
      )}

      {settingsFor && (
        <div className="ver-php-settings">
          <div className="ver-php-settings-head">
            <h3>PHP {settingsFor} extensions and settings</h3>
            <button className="btn btn-small btn-quiet" onClick={() => setSettingsFor(null)}>
              Close
            </button>
          </div>
          <PhpSettingsPanel version={settingsFor} />
        </div>
      )}

      {others.length > 0 && c.kind === "runtime" && (
        <details className="ver-more" open={others.some((a) => a.version === mine?.version) || undefined}>
          <summary>
            Other {c.name} versions you can install <span className="ver-section-count">{others.length}</span>
          </summary>
          <ul className="ver-list ver-list-other">
            {others.map((a) => (
              <OtherVersion
                key={a.version}
                a={a}
                locked={locked}
                progress={mine?.version === a.version ? <Progress name={c.name} busy={mine} inline /> : null}
                onInstall={() => onRun(c, a.version, "install")}
              />
            ))}
          </ul>
        </details>
      )}

      {c.note && <p className="field-hint ver-note">{c.note}</p>}
    </section>
  );
}

function OtherVersion({
  a,
  locked,
  progress,
  onInstall,
}: {
  a: Available;
  locked: boolean;
  /** Its download's progress, in place of the Install button while it runs. */
  progress: ReactNode;
  onInstall: () => void;
}) {
  const why = !a.downloadable ? `No ${isMac ? "Mac" : isLinux ? "Linux" : "Windows"} download yet` : !a.allowed ? "Needs a database backup first" : null;
  return (
    <li className="ver-row">
      <span className="ver-num">{a.version}</span>
      <span className="ver-labels">
        {a.labels.map((l) => (
          <span key={l} className={l === "ends-soon" ? "kind kind-warn" : "kind"}>
            {LABEL_TEXT[l]}
          </span>
        ))}
        {a.note && <span className="field-hint">{a.note}</span>}
      </span>
      <span className="ver-actions">
        {progress ? (
          progress
        ) : why ? (
          <span className="field-hint">{why}</span>
        ) : (
          <button className="btn btn-small" disabled={locked} onClick={onInstall}>
            <Download size={13} aria-hidden="true" /> Install{a.download_size ? ` · ${formatMb(a.download_size)}` : ""}
          </button>
        )}
      </span>
    </li>
  );
}

/** What is being done to a version; `inline` puts it in that version's row, by its buttons. */
function Progress({ name, busy, inline = false }: { name: string; busy: NonNullable<Busy>; inline?: boolean }) {
  const text =
    busy.what === "install"
      ? `Downloading ${name} ${busy.version}${busy.percent === null ? "…" : ` · ${busy.percent}%`}`
      : busy.what === "use"
        ? `Switching to ${name} ${busy.version} and restarting services…`
        : `Removing ${name} ${busy.version}…`;
  if (inline)
    return (
      <span className="ver-actions row-status" role="status">
        <LoaderCircle size={13} className="status-spin" aria-hidden="true" />
        <span>{text.replace(` ${name} ${busy.version}`, "")}</span>
        {busy.what === "install" && (
          <span
            className="bar bar-inline"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={busy.percent ?? undefined}
          >
            <span className="bar-fill" style={{ width: `${busy.percent ?? 30}%` }} />
          </span>
        )}
      </span>
    );
  return (
    <div className="set-progress ver-progress" role="status">
      <p className="field-hint">{text}</p>
      {busy.what === "install" && (
        <div
          className="bar"
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={busy.percent ?? undefined}
        >
          <span className="bar-fill" style={{ width: `${busy.percent ?? 30}%` }} />
        </div>
      )}
    </div>
  );
}

/** Asks before switching MySQL, with a backup of every database ticked by default. */
function SwitchConfirm({
  name,
  version,
  onCancel,
  onSwitch,
}: {
  name: string;
  version: string;
  onCancel: () => void;
  onSwitch: () => void;
}) {
  const [backupFirst, setBackupFirst] = useState(true);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function go() {
    setError(null);
    if (backupFirst) {
      setWorking(true);
      try {
        await createBackup(null);
      } catch (e) {
        const text = String(e);
        // Nothing of the user's own to lose: go ahead.
        if (!/no databases of your own/i.test(text)) {
          setWorking(false);
          setError(
            /NOT_CONNECTED|NEEDS_PASSWORD/.test(text)
              ? "NexDB needs to be connected to MySQL to back up. Open the Database page and connect, then try again."
              : `The backup didn't work, so nothing was switched. ${text}`,
          );
          return;
        }
      }
      setWorking(false);
    }
    onSwitch();
  }

  return (
    <div className="ver-confirm" role="group" aria-label={`Switch ${name} to ${version}`}>
      <p>
        <strong>
          Switch {name} to {version}?
        </strong>{" "}
        Your databases stay where they are. {name} stops for a moment and starts again with the new version.
      </p>
      <label className="set-check">
        <input
          type="checkbox"
          checked={backupFirst}
          disabled={working}
          onChange={(e) => setBackupFirst(e.target.checked)}
        />
        <span>Back up all my databases first (recommended)</span>
      </label>
      {working && (
        <p className="field-hint" role="status">
          Backing up your databases…
        </p>
      )}
      {error && (
        <p className="field-error" role="alert">
          {error} You can also untick the box to switch without a backup.
        </p>
      )}
      <div className="ver-confirm-actions">
        <button className="btn" disabled={working} onClick={onCancel}>
          Cancel
        </button>
        <button className="btn btn-primary" disabled={working} onClick={() => void go()}>
          Switch to {version}
        </button>
      </div>
    </div>
  );
}
