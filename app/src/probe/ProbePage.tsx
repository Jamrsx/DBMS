/**
 * NexProbe, NexDB's API tester, in its own window.
 * Free: a basic sender (method, URL, params, headers, body, response).
 * Paid plans and trial: history, collections, environments with {{variables}}, auth helpers and
 * a Laravel project's route list.
 * Design: docs/superpowers/specs/2026-12-13-nexdb-0.6.5-design.md
 */
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { Bookmark, Clock, FolderTree, Globe, Lock, Plus, Route as RouteIcon, Send, Square, Trash2, X } from "lucide-react";
import { BUY_URL, licenseStatus, licenseWorks } from "../lib/license";
import { indentJson } from "../lib/json";
import { listProjects, type Project } from "../lib/projects";
import { useSavedList } from "./useSavedList";
import {
  blankRequest,
  cancelSend,
  collectionsGet,
  collectionsSave,
  envsGet,
  envsSave,
  historyClear,
  historyList,
  routesGet,
  saveBody,
  secretSet,
  sendBasic,
  sendFull,
  type Auth,
  type Body,
  type Collection,
  type Environment,
  type HistoryItem,
  type Pair,
  type ProbeRequest,
  type ProbeResponse,
  type RouteList,
} from "../lib/probe";
import "./probe.css";

const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
type ReqTab = "params" | "headers" | "body" | "auth" | "options";
type SideTab = "history" | "collections" | "environments" | "routes";

const newId = () => Math.random().toString(36).slice(2, 10);
let runCounter = 1;

export function ProbePage({ project }: { project: string | null }) {
  const [full, setFull] = useState<boolean | null>(null);
  const [req, setReq] = useState<ProbeRequest>(blankRequest());
  const [auth, setAuth] = useState<Auth>({ kind: "none" });
  const [reqTab, setReqTab] = useState<ReqTab>("params");
  const [sideTab, setSideTab] = useState<SideTab>(project ? "routes" : "history");
  const [running, setRunning] = useState<number | null>(null);
  const [resp, setResp] = useState<ProbeResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const saved = useSavedList<Collection>(collectionsSave);
  const environments = useSavedList<Environment>(envsSave);
  const collections = saved.list;
  const envs = environments.list;
  // The saved request that is open, so it can be updated in place.
  const [openId, setOpenId] = useState<string | null>(null);
  const [envId, setEnvId] = useState<string | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);

  useEffect(() => {
    licenseStatus()
      .then((s) => setFull(licenseWorks(s)))
      .catch(() => setFull(false));
  }, []);

  const loadCollections = saved.load;
  const { load: loadEnvs, change: changeEnvs, flush: flushEnvs } = environments;
  const loadSaved = useCallback(async () => {
    const [h, c, e] = await Promise.all([historyList(), collectionsGet(), envsGet()]);
    setHistory(h);
    loadCollections(c);
    loadEnvs(e);
    return e;
  }, [loadCollections, loadEnvs]);

  // Paid: saved data, projects, and an environment for the project the window was opened on.
  useEffect(() => {
    if (!full) return;
    void (async () => {
      const e = await loadSaved().catch(() => [] as Environment[]);
      const info = await listProjects().catch(() => null);
      const list = info?.projects ?? [];
      setProjects(list);
      if (project) {
        let env = e.find((x) => x.project === project);
        if (!env) {
          env = { id: newId(), name: project, project, vars: [] };
          changeEnvs([...e, env]);
          await flushEnvs();
        }
        setEnvId(env.id);
        setReq((r) => (r.url ? r : { ...r, url: "{{base_url}}/" }));
      }
    })();
  }, [full, project, loadSaved, changeEnvs, flushEnvs]);

  // Free, opened on a project: start from its address.
  useEffect(() => {
    if (full === false && project) setReq((r) => (r.url ? r : { ...r, url: `http://${project}.test/` }));
  }, [full, project]);

  const send = async () => {
    if (!req.url.trim()) {
      setError("Type the address to send to, for example http://hms.test/api/users.");
      return;
    }
    const id = runCounter++;
    setRunning(id);
    setError(null);
    setResp(null);
    try {
      // The request uses the environment as saved, so save what was just typed first.
      if (full) await flushEnvs();
      const r = full ? await sendFull(id, req, envId, auth) : await sendBasic(id, req);
      setResp(r);
    } catch (e) {
      setError(String(e));
    } finally {
      setRunning(null);
      if (full) historyList().then(setHistory).catch(() => undefined);
    }
  };

  const cancel = () => {
    if (running !== null) void cancelSend(running);
  };

  const env = envs.find((e) => e.id === envId) ?? null;
  const routeProject = env?.project ?? project;

  return (
    <div className="probe-window">
      <aside className="probe-side" aria-label="Saved requests">
        <div className="probe-side-tabs" role="tablist">
          {(
            [
              ["history", "History", Clock],
              ["collections", "Saved", Bookmark],
              ["environments", "Environments", Globe],
              ["routes", "Routes", RouteIcon],
            ] as const
          ).map(([id, label, Icon]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={sideTab === id}
              className={sideTab === id ? "probe-tab current" : "probe-tab"}
              onClick={() => setSideTab(id)}
              title={label}
              data-tour={`probe-${id}`}
            >
              <Icon size={14} aria-hidden="true" />
              <span>{label}</span>
            </button>
          ))}
        </div>
        <div className="probe-side-body" data-tour="probe-side">
          {full === false ? (
            <Locked what="History, saved requests, environments with {{variables}} and your Laravel routes" />
          ) : full === null ? null : sideTab === "history" ? (
            <HistoryPanel
              items={history}
              onPick={(h) => {
                setReq(h.request);
                // Its own sign-in and environment, never the ones left from another request.
                setAuth(h.auth ?? { kind: "none" });
                setEnvId(envs.some((e) => e.id === h.env) ? h.env : null);
                setOpenId(null);
              }}
              onClear={async () => {
                await historyClear();
                setHistory([]);
              }}
            />
          ) : sideTab === "collections" ? (
            <CollectionsPanel
              list={collections}
              onPick={(s) => {
                setReq(s.request);
                setAuth(s.auth);
                if (envs.some((e) => e.id === s.env)) setEnvId(s.env);
                setOpenId(s.id);
              }}
              onSave={saved.change}
              problem={saved.problem}
              openId={openId}
              onOpen={setOpenId}
              current={{ request: req, auth, env: envId }}
            />
          ) : sideTab === "environments" ? (
            <EnvironmentsPanel
              list={envs}
              projects={projects}
              current={envId}
              onPick={setEnvId}
              onSave={environments.change}
              problem={environments.problem}
            />
          ) : (
            <RoutesPanel
              project={routeProject}
              onPick={(method, uri) => {
                setOpenId(null);
                setReq((r) => ({ ...r, method, url: `{{base_url}}/${uri.replace(/^\//, "")}` }));
                if (!envId && routeProject) {
                  const e = envs.find((x) => x.project === routeProject);
                  if (e) setEnvId(e.id);
                }
              }}
            />
          )}
        </div>
      </aside>

      <main className="probe-main">
        <header className="probe-head">
          <h1>
            NexProbe{project ? <span className="probe-project"> · {project}</span> : null}
          </h1>
          {full ? (
            <label className="probe-env" data-tour="probe-env">
              <span>Environment</span>
              <select value={envId ?? ""} onChange={(e) => setEnvId(e.target.value || null)}>
                <option value="">None</option>
                {envs.map((e) => (
                  <option key={e.id} value={e.id}>
                    {e.name}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
        </header>

        <form
          className="probe-bar"
          onSubmit={(e) => {
            e.preventDefault();
            void send();
          }}
        >
          <select aria-label="Method" value={req.method} onChange={(e) => setReq({ ...req, method: e.target.value })}>
            {METHODS.map((m) => (
              <option key={m}>{m}</option>
            ))}
          </select>
          <input
            aria-label="Address"
            className="probe-url"
            placeholder={full ? "{{base_url}}/api/users or http://hms.test/api/users" : "http://hms.test/api/users"}
            value={req.url}
            onChange={(e) => setReq({ ...req, url: e.target.value })}
            spellCheck={false}
          />
          {running !== null ? (
            <button type="button" className="btn" onClick={cancel}>
              <Square size={14} aria-hidden="true" /> Cancel
            </button>
          ) : (
            <button type="submit" className="btn btn-primary" data-tour="probe-send">
              <Send size={14} aria-hidden="true" /> Send
            </button>
          )}
        </form>

        <div className="probe-tabs" role="tablist">
          {(["params", "headers", "body", "auth", "options"] as ReqTab[]).map((t) => (
            <button
              key={t}
              type="button"
              role="tab"
              aria-selected={reqTab === t}
              className={reqTab === t ? "probe-tab current" : "probe-tab"}
              onClick={() => setReqTab(t)}
            >
              {t === "params" ? "Params" : t === "headers" ? "Headers" : t === "body" ? "Body" : t === "auth" ? "Auth" : "Options"}
              {t === "auth" && full === false ? <Lock size={11} aria-label="paid plans" /> : null}
            </button>
          ))}
        </div>

        <section className="probe-req">
          {reqTab === "params" ? (
            <Pairs rows={req.query} onChange={(query) => setReq({ ...req, query })} keyLabel="Name" />
          ) : reqTab === "headers" ? (
            <Pairs rows={req.headers} onChange={(headers) => setReq({ ...req, headers })} keyLabel="Header" />
          ) : reqTab === "body" ? (
            <BodyEditor body={req.body} onChange={(body) => setReq({ ...req, body })} />
          ) : reqTab === "auth" ? (
            full ? <AuthEditor auth={auth} onChange={setAuth} /> : <Locked what="Bearer tokens and Basic sign-in, kept encrypted" />
          ) : (
            <div className="probe-options">
              <label>
                <input type="checkbox" checked={req.followRedirects} onChange={(e) => setReq({ ...req, followRedirects: e.target.checked })} />{" "}
                Follow redirects
              </label>
              <label>
                <input type="checkbox" checked={req.ignoreCert} onChange={(e) => setReq({ ...req, ignoreCert: e.target.checked })} /> Ignore
                certificate errors (only for sites you trust)
              </label>
              <p className="probe-hint">NexDB's own HTTPS for .test sites is always trusted.</p>
            </div>
          )}
        </section>

        <section className="probe-resp" data-tour="probe-resp" aria-live="polite">
          {running !== null ? (
            <Loading text="Waiting for the answer…" />
          ) : error ? (
            <p className="probe-error" role="alert">
              {error}
            </p>
          ) : resp ? (
            <ResponseView resp={resp} />
          ) : (
            <p className="probe-hint">Type an address and press Send. The answer shows here.</p>
          )}
        </section>
      </main>
    </div>
  );
}

function Loading({ text }: { text: string }) {
  return (
    <p className="probe-loading" role="status">
      <span className="spinner" aria-hidden="true" />
      {text}
    </p>
  );
}

function Locked({ what }: { what: string }) {
  return (
    <div className="probe-locked">
      <Lock size={18} aria-hidden="true" />
      <p>
        <strong>Available on paid plans.</strong> {what}.
      </p>
      <button type="button" className="btn btn-small" onClick={() => void openUrl(BUY_URL)}>
        See plans
      </button>
    </div>
  );
}

function Pairs({ rows, onChange, keyLabel }: { rows: Pair[]; onChange: (rows: Pair[]) => void; keyLabel: string }) {
  const shown: Pair[] = [...rows, ["", ""]];
  const set = (i: number, k: string, v: string) => {
    const next = shown.map((r, j) => (j === i ? ([k, v] as Pair) : r)).filter(([a, b], j) => j < shown.length - 1 || a || b);
    onChange(next.filter(([a, b]) => a || b));
  };
  return (
    <div className="probe-pairs">
      {shown.map(([k, v], i) => (
        <div className="probe-pair" key={i}>
          <input aria-label={keyLabel} placeholder={keyLabel} value={k} onChange={(e) => set(i, e.target.value, v)} spellCheck={false} />
          <input aria-label="Value" placeholder="Value" value={v} onChange={(e) => set(i, k, e.target.value)} spellCheck={false} />
          {i < shown.length - 1 ? (
            <button type="button" className="btn btn-small btn-icon" aria-label="Remove" onClick={() => onChange(rows.filter((_, j) => j !== i))}>
              <X size={13} />
            </button>
          ) : (
            <span className="probe-pair-gap" />
          )}
        </div>
      ))}
    </div>
  );
}

function BodyEditor({ body, onChange }: { body: Body; onChange: (b: Body) => void }) {
  const kinds: [Body["kind"], string][] = [
    ["none", "None"],
    ["json", "JSON"],
    ["form", "Form"],
    ["raw", "Raw"],
  ];
  const jsonProblem = useMemo(() => {
    if (body.kind !== "json" || !body.text.trim()) return null;
    // Variables are filled in before sending, so swap them for a value first.
    try {
      JSON.parse(body.text.replace(/\{\{[^}]+\}\}/g, "0"));
      return null;
    } catch (e) {
      return `This isn't valid JSON yet: ${(e as Error).message}`;
    }
  }, [body]);
  return (
    <div className="probe-body">
      <div className="probe-seg" role="radiogroup" aria-label="Body type">
        {kinds.map(([k, label]) => (
          <button
            key={k}
            type="button"
            role="radio"
            aria-checked={body.kind === k}
            className={body.kind === k ? "current" : ""}
            onClick={() =>
              onChange(
                k === "none"
                  ? { kind: "none" }
                  : k === "json"
                    ? { kind: "json", text: "text" in body ? body.text : "{\n  \n}" }
                    : k === "form"
                      ? { kind: "form", fields: body.kind === "form" ? body.fields : [] }
                      : { kind: "raw", text: "text" in body ? body.text : "", contentType: "text/plain" },
              )
            }
          >
            {label}
          </button>
        ))}
      </div>
      {body.kind === "json" || body.kind === "raw" ? (
        <>
          {body.kind === "raw" ? (
            <input
              className="probe-ctype"
              aria-label="Content type"
              value={body.contentType}
              onChange={(e) => onChange({ ...body, contentType: e.target.value })}
            />
          ) : null}
          <textarea
            aria-label="Body"
            className="probe-text"
            value={body.text}
            spellCheck={false}
            onChange={(e) => onChange({ ...body, text: e.target.value })}
          />
          {jsonProblem ? <p className="probe-warn">{jsonProblem}</p> : null}
        </>
      ) : body.kind === "form" ? (
        <Pairs rows={body.fields} onChange={(fields) => onChange({ kind: "form", fields })} keyLabel="Field" />
      ) : (
        <p className="probe-hint">No body is sent.</p>
      )}
    </div>
  );
}

function AuthEditor({ auth, onChange }: { auth: Auth; onChange: (a: Auth) => void }) {
  const [secret, setSecret] = useState("");
  const [saved, setSaved] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const save = async () => {
    if (auth.kind === "none" || !secret) return;
    try {
      // A new id each time: other saved requests may still use the token kept under the old one.
      const secretId = newId();
      await secretSet(secretId, secret);
      onChange({ ...auth, secretId });
      setSecret("");
      setSaved("Saved, encrypted on this computer. It is never shown again.");
      setProblem(null);
    } catch (e) {
      setProblem(String(e));
    }
  };
  return (
    <div className="probe-auth">
      <div className="probe-seg" role="radiogroup" aria-label="Auth type">
        {(
          [
            ["none", "None"],
            ["bearer", "Bearer token"],
            ["basic", "Basic"],
          ] as const
        ).map(([k, label]) => (
          <button
            key={k}
            type="button"
            role="radio"
            aria-checked={auth.kind === k}
            className={auth.kind === k ? "current" : ""}
            onClick={() => {
              setSaved(null);
              onChange(
                k === "none"
                  ? { kind: "none" }
                  : k === "bearer"
                    ? { kind: "bearer", secretId: auth.kind !== "none" ? auth.secretId : newId() }
                    : { kind: "basic", user: auth.kind === "basic" ? auth.user : "", secretId: auth.kind !== "none" ? auth.secretId : newId() },
              );
            }}
          >
            {label}
          </button>
        ))}
      </div>
      {auth.kind === "basic" ? (
        <input aria-label="User name" placeholder="User name" value={auth.user} onChange={(e) => onChange({ ...auth, user: e.target.value })} />
      ) : null}
      {auth.kind !== "none" ? (
        <div className="probe-secret">
          <input
            type="password"
            aria-label={auth.kind === "bearer" ? "Token" : "Password"}
            placeholder={auth.kind === "bearer" ? "Paste the token" : "Password"}
            value={secret}
            onChange={(e) => setSecret(e.target.value)}
          />
          <button type="button" className="btn btn-small" disabled={!secret} onClick={() => void save()}>
            Save
          </button>
        </div>
      ) : (
        <p className="probe-hint">No sign-in is added. You can still add an Authorization header by hand.</p>
      )}
      {saved ? <p className="probe-hint">{saved}</p> : null}
      {problem ? <p className="probe-error">{problem}</p> : null}
    </div>
  );
}

function ResponseView({ resp }: { resp: ProbeResponse }) {
  const [tab, setTab] = useState<"body" | "headers">("body");
  const [savedTo, setSavedTo] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const tone = resp.status < 300 ? "ok" : resp.status < 400 ? "info" : resp.status < 500 ? "warn" : "bad";
  const pretty = useMemo(() => {
    if (!resp.body) return null;
    const type = resp.headers.find(([k]) => k.toLowerCase() === "content-type")?.[1] ?? "";
    if (!type.includes("json") && !/^\s*[[{]/.test(resp.body)) return null;
    return indentJson(resp.body);
  }, [resp]);
  return (
    <div className="probe-response">
      <div className="probe-status">
        <span className={`probe-chip ${tone}`}>
          {resp.status} {resp.statusText}
        </span>
        <span>{resp.elapsedMs} ms</span>
        <span>{size(resp.size)}</span>
        <div className="probe-tabs small" role="tablist">
          <button type="button" role="tab" aria-selected={tab === "body"} className={tab === "body" ? "probe-tab current" : "probe-tab"} onClick={() => setTab("body")}>
            Body
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "headers"}
            className={tab === "headers" ? "probe-tab current" : "probe-tab"}
            onClick={() => setTab("headers")}
          >
            Headers ({resp.headers.length})
          </button>
        </div>
      </div>
      {tab === "headers" ? (
        <table className="probe-headers">
          <tbody>
            {resp.headers.map(([k, v], i) => (
              <tr key={i}>
                <th>{k}</th>
                <td>{v}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : resp.bodyFile ? (
        <div className="probe-file">
          <p>{resp.note}</p>
          <button
            type="button"
            className="btn btn-small"
            onClick={async () => {
              try {
                const to = await saveBody(resp.bodyFile!);
                setSavedTo(to);
                void revealItemInDir(to);
              } catch (e) {
                setProblem(String(e));
              }
            }}
          >
            Save to Downloads
          </button>
          {savedTo ? <p className="probe-hint">Saved as {savedTo}</p> : null}
          {problem ? <p className="probe-error">{problem}</p> : null}
        </div>
      ) : resp.body ? (
        <pre className="probe-pre">{pretty && pretty.length <= COLOR_LIMIT ? <JsonColors text={pretty} /> : (pretty ?? resp.body)}</pre>
      ) : (
        <p className="probe-hint">The answer has no body.</p>
      )}
    </div>
  );
}

/** Longer JSON is shown without colours: a piece per value would freeze the window. */
const COLOR_LIMIT = 200_000;

/** JSON with simple syntax colours: keys, strings, numbers, true/false/null. */
function JsonColors({ text }: { text: string }) {
  const parts: ReactNode[] = [];
  const re = /("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(text))) {
    if (m.index > last) parts.push(text.slice(last, m.index));
    if (m[1]) {
      parts.push(
        <span key={i++} className={m[2] ? "j-key" : "j-str"}>
          {m[1]}
        </span>,
      );
      if (m[2]) parts.push(m[2]);
    } else if (m[3]) {
      parts.push(
        <span key={i++} className="j-lit">
          {m[3]}
        </span>,
      );
    } else {
      parts.push(
        <span key={i++} className="j-num">
          {m[4]}
        </span>,
      );
    }
    last = re.lastIndex;
  }
  parts.push(text.slice(last));
  return <>{parts}</>;
}

function size(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

function HistoryPanel({ items, onPick, onClear }: { items: HistoryItem[]; onPick: (h: HistoryItem) => void; onClear: () => void }) {
  if (!items.length) return <p className="probe-hint">Requests you send show here, newest first.</p>;
  return (
    <>
      <ul className="probe-list">
        {items.map((h, i) => (
          <li key={i}>
            <button type="button" onClick={() => onPick(h)} title={h.request.url}>
              <span className={`probe-method m-${h.request.method.toLowerCase()}`}>{h.request.method}</span>
              <span className="probe-list-url">{h.request.url}</span>
              {h.status ? <span className="probe-list-status">{h.status}</span> : <span className="probe-list-status bad">failed</span>}
            </button>
          </li>
        ))}
      </ul>
      <button type="button" className="btn btn-small btn-quiet" onClick={onClear}>
        <Trash2 size={13} aria-hidden="true" /> Clear history
      </button>
    </>
  );
}

function CollectionsPanel({
  list,
  onPick,
  onSave,
  problem,
  openId,
  onOpen,
  current,
}: {
  list: Collection[];
  onPick: (s: Collection["items"][number]) => void;
  onSave: (next: Collection[]) => void;
  problem: string | null;
  openId: string | null;
  onOpen: (id: string) => void;
  current: { request: ProbeRequest; auth: Auth; env: string | null };
}) {
  const [name, setName] = useState("");
  const [into, setInto] = useState<string>(list[0]?.id ?? "");
  const open = list.flatMap((c) => c.items).find((s) => s.id === openId);
  const changed = open && JSON.stringify([open.request, open.auth, open.env]) !== JSON.stringify([current.request, current.auth, current.env]);
  const update = () =>
    onSave(list.map((c) => ({ ...c, items: c.items.map((s) => (s.id === openId ? { ...s, ...current } : s)) })));
  const add = () => {
    const label = name.trim() || `${current.request.method} ${current.request.url}`;
    let next = list;
    let target = list.find((c) => c.id === into);
    if (!target) {
      target = { id: newId(), name: "My requests", items: [] };
      next = [...list, target];
    }
    const item = { id: newId(), name: label, request: current.request, auth: current.auth, env: current.env };
    next = next.map((c) => (c.id === target!.id ? { ...c, items: [...c.items, item] } : c));
    onSave(next);
    onOpen(item.id);
    setName("");
    setInto(target.id);
  };
  return (
    <div className="probe-collections">
      <div className="probe-save-row">
        <input aria-label="Name for this request" placeholder="Name this request" value={name} onChange={(e) => setName(e.target.value)} />
        {list.length > 1 ? (
          <select aria-label="Folder" value={into} onChange={(e) => setInto(e.target.value)}>
            {list.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        ) : null}
        <button type="button" className="btn btn-small" onClick={add}>
          <Plus size={13} aria-hidden="true" /> Save
        </button>
      </div>
      {open && changed ? (
        <button type="button" className="btn btn-small" onClick={update} title="Replace the saved request with what is on screen">
          <Bookmark size={13} aria-hidden="true" /> Update “{open.name}”
        </button>
      ) : null}
      {problem ? <p className="probe-error">{problem}</p> : null}
      <button
        type="button"
        className="btn btn-small btn-quiet"
        onClick={() => onSave([...list, { id: newId(), name: `Folder ${list.length + 1}`, items: [] }])}
      >
        <FolderTree size={13} aria-hidden="true" /> New folder
      </button>
      {list.length === 0 ? <p className="probe-hint">Save requests you use often. They stay here between sessions.</p> : null}
      {list.map((c) => (
        <details key={c.id} open>
          <summary>
            <input
              className="probe-folder-name"
              aria-label="Folder name"
              value={c.name}
              onChange={(e) => onSave(list.map((x) => (x.id === c.id ? { ...x, name: e.target.value } : x)))}
            />
          </summary>
          <ul className="probe-list">
            {c.items.map((s) => (
              <li key={s.id}>
                <button type="button" onClick={() => onPick(s)} title={s.request.url}>
                  <span className={`probe-method m-${s.request.method.toLowerCase()}`}>{s.request.method}</span>
                  <span className="probe-list-url">{s.name}</span>
                </button>
                <button
                  type="button"
                  className="btn btn-small btn-icon"
                  aria-label={`Delete ${s.name}`}
                  onClick={() => onSave(list.map((x) => (x.id === c.id ? { ...x, items: x.items.filter((y) => y.id !== s.id) } : x)))}
                >
                  <X size={12} />
                </button>
              </li>
            ))}
          </ul>
        </details>
      ))}
    </div>
  );
}

function EnvironmentsPanel({
  list,
  projects,
  current,
  onPick,
  onSave,
  problem,
}: {
  list: Environment[];
  projects: Project[];
  current: string | null;
  onPick: (id: string | null) => void;
  onSave: (next: Environment[]) => void;
  problem: string | null;
}) {
  const env = list.find((e) => e.id === current) ?? null;
  const update = (next: Environment) => onSave(list.map((e) => (e.id === next.id ? next : e)));
  return (
    <div className="probe-envs">
      {problem ? (
        <p className="probe-error" role="alert">
          {problem}
        </p>
      ) : null}
      <p className="probe-hint">
        Use a variable as <code>{"{{name}}"}</code> in the address, headers or body. An environment linked to a project gets{" "}
        <code>{"{{base_url}}"}</code> from its address.
      </p>
      <ul className="probe-list">
        {list.map((e) => (
          <li key={e.id}>
            <button type="button" className={e.id === current ? "current" : ""} onClick={() => onPick(e.id)}>
              <Globe size={13} aria-hidden="true" />
              <span className="probe-list-url">{e.name}</span>
            </button>
          </li>
        ))}
      </ul>
      <button
        type="button"
        className="btn btn-small btn-quiet"
        onClick={() => {
          const e = { id: newId(), name: `Environment ${list.length + 1}`, project: null, vars: [] };
          onSave([...list, e]);
          onPick(e.id);
        }}
      >
        <Plus size={13} aria-hidden="true" /> New environment
      </button>
      {env ? (
        <div className="probe-env-edit">
          <input aria-label="Environment name" value={env.name} onChange={(e) => update({ ...env, name: e.target.value })} />
          <label>
            <span>Project</span>
            <select value={env.project ?? ""} onChange={(e) => update({ ...env, project: e.target.value || null })}>
              <option value="">None</option>
              {projects.map((p) => (
                <option key={p.name} value={p.name}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
          <Pairs rows={env.vars} onChange={(vars) => update({ ...env, vars })} keyLabel="Variable" />
          <button
            type="button"
            className="btn btn-small btn-quiet"
            onClick={() => {
              onPick(null);
              onSave(list.filter((e) => e.id !== env.id));
            }}
          >
            <Trash2 size={13} aria-hidden="true" /> Delete environment
          </button>
        </div>
      ) : null}
    </div>
  );
}

function RoutesPanel({ project, onPick }: { project: string | null; onPick: (method: string, uri: string) => void }) {
  const [list, setList] = useState<RouteList | null>(null);
  const [loading, setLoading] = useState(false);
  const [details, setDetails] = useState(false);
  const [filter, setFilter] = useState("");
  const asked = useRef<string | null>(null);
  const load = useCallback(async () => {
    if (!project) return;
    setLoading(true);
    try {
      setList(await routesGet(project));
    } catch (e) {
      setList({ routes: [], error: String(e), details: null });
    } finally {
      setLoading(false);
    }
  }, [project]);
  useEffect(() => {
    if (project && asked.current !== project) {
      asked.current = project;
      void load();
    }
  }, [project, load]);
  if (!project) return <p className="probe-hint">Pick an environment linked to a Laravel project to see its routes.</p>;
  if (loading) return <Loading text={`Asking Laravel for ${project}'s routes…`} />;
  if (!list) return null;
  if (list.error)
    return (
      <div>
        <p className="probe-error">{list.error}</p>
        {list.details ? (
          <>
            <button type="button" className="btn btn-small btn-quiet" onClick={() => setDetails(!details)}>
              {details ? "Hide details" : "Show details"}
            </button>
            {details ? <pre className="probe-pre small">{list.details}</pre> : null}
          </>
        ) : null}
        <button type="button" className="btn btn-small" onClick={() => void load()}>
          Try again
        </button>
      </div>
    );
  const shown = list.routes.filter((r) => !filter || r.uri.includes(filter) || r.name?.includes(filter));
  return (
    <div>
      <input aria-label="Filter routes" placeholder="Filter routes" value={filter} onChange={(e) => setFilter(e.target.value)} />
      <ul className="probe-list">
        {shown.map((r, i) => (
          <li key={i}>
            <button type="button" onClick={() => onPick(r.methods[0] ?? "GET", r.uri)} title={r.name ?? r.uri}>
              <span className={`probe-method m-${(r.methods[0] ?? "get").toLowerCase()}`}>{r.methods.join(" ")}</span>
              <span className="probe-list-url">
                {r.uri.split(/(\{[^}]+\})/).map((part, j) =>
                  part.startsWith("{") ? (
                    <mark key={j} title="Replace this with a real value">
                      {part}
                    </mark>
                  ) : (
                    part
                  ),
                )}
              </span>
            </button>
          </li>
        ))}
      </ul>
      {!shown.length ? <p className="probe-hint">No routes match.</p> : null}
    </div>
  );
}
