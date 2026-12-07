import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Error returned by the NANO core. `code` is stable, `message` is Dari. */
export class ApiError extends Error {
  code: string;
  field?: string;
  constructor(code: string, message: string, field?: string) {
    super(message);
    this.code = code;
    this.field = field;
  }
}

type Listener = (err: ApiError) => void;

let token: string | null = null;
const authListeners = new Set<Listener>();

export function setToken(t: string | null) {
  token = t;
}

export function getToken() {
  return token;
}

/** Called whenever the backend reports that the session is no longer valid. */
export function onAuthError(fn: Listener) {
  authListeners.add(fn);
  return () => {
    authListeners.delete(fn);
  };
}

const AUTH_CODES = new Set(["UNAUTHENTICATED", "SESSION_EXPIRED", "ACCOUNT_DISABLED"]);

export function isTauri() {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Call a NANO core method. Every call is authorised by the backend. */
export async function rpc<T = any>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  try {
    if (!isTauri() && import.meta.env.DEV && import.meta.env.VITE_DEV_BRIDGE) return await bridge<T>(method, params);
    return await invoke<T>("rpc", { token, method, params });
  } catch (e: any) {
    const err =
      e && typeof e === "object" && "code" in e
        ? new ApiError(e.code, e.message, e.field)
        : new ApiError("INTERNAL", typeof e === "string" ? e : "خطای ناشناخته");
    if (AUTH_CODES.has(err.code) && method !== "auth.login") {
      authListeners.forEach((fn) => fn(err));
    }
    throw err;
  }
}

export function errorMessage(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  if (e instanceof Error) return e.message;
  return String(e);
}

/**
 * Development only (`npm run dev:browser`): call the core through the local
 * dev bridge instead of Tauri. Removed from production builds.
 */
async function bridge<T>(method: string, params: Record<string, unknown>): Promise<T> {
  const r = await fetch("/rpc", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ token, method, params }) });
  const body = await r.json();
  if ("err" in body) throw body.err;
  return body.ok as T;
}

const dataListeners = new Set<() => void>();
let dataListening = false;

/**
 * Called when the background synchronization downloaded changes from other
 * computers, so open pages can show them without a manual refresh.
 */
export function onDataChanged(fn: () => void) {
  dataListeners.add(fn);
  if (!dataListening && isTauri()) {
    dataListening = true;
    listen("data-changed", () => dataListeners.forEach((f) => f())).catch(() => {
      dataListening = false;
    });
  }
  return () => {
    dataListeners.delete(fn);
  };
}
