import { invoke } from "./invoke";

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
export const openProbeWindow = (project?: string) => invoke("probe_window", { project: project ?? null });

export const sendBasic = (runId: number, req: ProbeRequest) => invoke<ProbeResponse>("api_send", { runId, req });
export const sendFull = (runId: number, req: ProbeRequest, env: string | null, auth: Auth) =>
  invoke<ProbeResponse>("api_send_full", { runId, req, env, auth });
export const cancelSend = (runId: number) => invoke("api_cancel", { runId });
/** Saves a response NexProbe couldn't show into Downloads; returns where. */
export const saveBody = (from: string) => invoke<string>("api_save_body", { from });

export const historyList = () => invoke<HistoryItem[]>("probe_history_list");
export const historyClear = () => invoke("probe_history_clear");
export const collectionsGet = () => invoke<Collection[]>("probe_collections_get");
export const collectionsSave = (list: Collection[]) => invoke("probe_collections_save", { list });
export const envsGet = () => invoke<Environment[]>("probe_envs_get");
export const envsSave = (list: Environment[]) => invoke("probe_envs_save", { list });
export const secretSet = (id: string, value: string) => invoke("probe_secret_set", { id, value });
export const secretDelete = (id: string) => invoke("probe_secret_delete", { id });
export const routesGet = (project: string) => invoke<RouteList>("probe_routes", { project });
