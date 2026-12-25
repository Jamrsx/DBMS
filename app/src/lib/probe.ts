import { invoke, pause } from "./invoke";
import { isPractice } from "./practice";
import { inDesktopApp } from "./scan";

/** NexProbe, NexDB's API tester. Design: docs/superpowers/specs/2026-12-13-nexdb-0.6.5-design.md */

export type Pair = [string, string];

export type Body =
  | { kind: "none" }
  | { kind: "json"; text: string }
  | { kind: "form"; fields: Pair[] }
  | { kind: "raw"; text: string; contentType: string };

export type Auth =
  | { kind: "none" }
  | { kind: "bearer"; secretId: string }
  | { kind: "basic"; user: string; secretId: string };

export interface ProbeRequest {
  method: string;
  url: string;
  query: Pair[];
  headers: Pair[];
  body: Body;
  ignoreCert: boolean;
  followRedirects: boolean;
}

export interface ProbeResponse {
  status: number;
  statusText: string;
  headers: Pair[];
  body: string | null;
  bodyFile: string | null;
  size: number;
  elapsedMs: number;
  note: string | null;
}

export interface HistoryItem {
  at: string;
  request: ProbeRequest;
  auth: Auth;
  env: string | null;
  status: number | null;
  elapsedMs: number | null;
}

export interface SavedRequest {
  id: string;
  name: string;
  request: ProbeRequest;
  auth: Auth;
  env: string | null;
}

export interface Collection {
  id: string;
  name: string;
  items: SavedRequest[];
}

export interface Environment {
  id: string;
  name: string;
  project: string | null;
  vars: Pair[];
}

export interface Route {
  methods: string[];
  uri: string;
  name: string | null;
  isApi: boolean;
}

export interface RouteList {
  routes: Route[];
  error: string | null;
  details: string | null;
}

export const blankRequest = (url = ""): ProbeRequest => ({
  method: "GET",
  url,
  query: [],
  headers: [],
  body: { kind: "none" },
  ignoreCert: false,
  followRedirects: true,
});

/** Opens NexProbe in a window of its own. */
/** Practice mode shows NexProbe inside the main window (see Shell); true opens it, false closes it. */
export const PROBE_PRACTICE = "nexdb:probe-practice";
export const showProbePractice = (open: boolean) => {
  if (open) sample = freshSample();
  window.dispatchEvent(new CustomEvent(PROBE_PRACTICE, { detail: open }));
};

export const openProbeWindow = async (project?: string): Promise<unknown> => {
  if (isPractice()) return showProbePractice(true);
  return invoke("probe_window", { project: project ?? null });
};

export const sendBasic = (runId: number, req: ProbeRequest) =>
  inDesktopApp ? invoke<ProbeResponse>("api_send", { runId, req }) : sampleSend(req);
export const sendFull = (runId: number, req: ProbeRequest, env: string | null, auth: Auth) =>
  inDesktopApp ? invoke<ProbeResponse>("api_send_full", { runId, req, env, auth }) : sampleSend(req, env, auth);
export const cancelSend = (runId: number) => invoke("api_cancel", { runId });
/** Copies a too-big answer to Downloads; returns where. */
export const saveBody = (from: string) => invoke<string>("api_save_body", { from });

export const historyList = async () => (inDesktopApp ? invoke<HistoryItem[]>("probe_history_list") : sample.history);
export const historyClear = async () => {
  if (inDesktopApp) return invoke("probe_history_clear");
  sample.history = [];
};
export const collectionsGet = async () =>
  inDesktopApp ? invoke<Collection[]>("probe_collections_get") : sample.collections;
/** Saves the changes from `base` (what this window had) to `list`; returns the list as it is now. */
export const collectionsSave = async (base: Collection[], list: Collection[]) => {
  if (inDesktopApp) return invoke<Collection[]>("probe_collections_save", { base, list });
  return (sample.collections = list);
};
export const envsGet = async () => (inDesktopApp ? invoke<Environment[]>("probe_envs_get") : sample.envs);
export const envsSave = async (base: Environment[], list: Environment[]) => {
  if (inDesktopApp) return invoke<Environment[]>("probe_envs_save", { base, list });
  return (sample.envs = list);
};
export const secretSet = (id: string, value: string) => invoke("probe_secret_set", { id, value });
export const secretDelete = (id: string) => invoke("probe_secret_delete", { id });
export const routesGet = async (project: string): Promise<RouteList> => {
  if (inDesktopApp) return invoke<RouteList>("probe_routes", { project });
  await pause(600);
  return { routes: SAMPLE_ROUTES, error: null, details: null };
};

/* Sample data for practice mode and the browser preview: nothing is sent or saved. */

const SAMPLE_ROUTES: Route[] = [
  { methods: ["GET"], uri: "api/posts", name: "posts.index", isApi: true },
  { methods: ["POST"], uri: "api/posts", name: "posts.store", isApi: true },
  { methods: ["GET"], uri: "api/posts/{post}", name: "posts.show", isApi: true },
  { methods: ["DELETE"], uri: "api/posts/{post}", name: "posts.destroy", isApi: true },
];

const freshSample = () => ({
  history: [] as HistoryItem[],
  collections: [
    {
      id: "blog-api",
      name: "Blog API",
      items: [
        {
          id: "list-posts",
          name: "List posts",
          request: { ...blankRequest("{{base_url}}/api/posts") },
          auth: { kind: "none" } as Auth,
          env: "blog",
        },
      ],
    },
  ] as Collection[],
  envs: [{ id: "blog", name: "blog", project: "blog", vars: [] }] as Environment[],
});
let sample = freshSample();

async function sampleSend(req: ProbeRequest, env: string | null = null, auth: Auth = { kind: "none" }): Promise<ProbeResponse> {
  await pause(500);
  const body = JSON.stringify({
    data: [
      { id: 1, title: "Hello from the blog", published: true },
      { id: 2, title: "Second post", published: false },
    ],
    total: 2,
  });
  sample.history = [{ at: new Date().toISOString(), request: req, auth, env, status: 200, elapsedMs: 42 }, ...sample.history];
  return {
    status: 200,
    statusText: "OK",
    headers: [
      ["content-type", "application/json"],
      ["x-sample", "practice"],
    ],
    body,
    bodyFile: null,
    size: body.length,
    elapsedMs: 42,
    note: null,
  };
}
