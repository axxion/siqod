import type { Store } from "./store.ts";

type Reply = [number, string];

function dump(v: unknown): string {
  return JSON.stringify(v).replace(/[\u007f-￿]/g, (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"));
}

function failure(status: number, message: string): Reply {
  return [status, dump({ error: message })];
}

function queryDone(query: string): boolean | null {
  const v = new URLSearchParams(query).get("done");
  if (v === "true") return true;
  if (v === "false") return false;
  return null;
}

function parseBody(body: string): Record<string, unknown> | null {
  let v: unknown;
  try {
    v = JSON.parse(body);
  } catch {
    return null;
  }
  return typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
}

function textOf(v: Record<string, unknown>, key: string): string | null {
  const x = v[key];
  return typeof x === "string" ? x : null;
}

function boolOf(v: Record<string, unknown>, key: string): boolean | null {
  const x = v[key];
  return typeof x === "boolean" ? x : null;
}

function create(store: Store, body: string): Reply {
  const v = parseBody(body);
  const title = v !== null ? textOf(v, "title") : null;
  if (!title || !title.trim()) return failure(400, "title required");
  return [201, dump(store.add(title))];
}

function change(store: Store, id: number, body: string): Reply {
  if (store.find(id) === null) return failure(404, "not found");
  const v = parseBody(body);
  if (v === null) return failure(400, "bad json");
  return [200, dump(store.update(id, textOf(v, "title"), boolOf(v, "done")))];
}

function byId(store: Store, method: string, idText: string, body: string): Reply {
  if (!/^[0-9]+$/.test(idText)) return failure(400, "bad id");
  const id = Number(idText);
  if (method === "GET") {
    const t = store.find(id);
    return t ? [200, dump(t)] : failure(404, "not found");
  }
  if (method === "PATCH") return change(store, id, body);
  if (method === "DELETE") {
    if (store.find(id) === null) return failure(404, "not found");
    store.remove(id);
    return [204, ""];
  }
  return failure(405, "method not allowed");
}

export function handle(store: Store, method: string, path: string, query: string, body: string): Reply {
  const parts = path.split("/");
  if (path === "/todos") {
    if (method === "GET") return [200, dump(store.list(queryDone(query)))];
    if (method === "POST") return create(store, body);
    return failure(405, "method not allowed");
  }
  if (parts.length === 3 && parts[1] === "todos") return byId(store, method, parts[2] as string, body);
  return failure(404, "no route");
}
