import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, onDataChanged, rpc } from "./api";

/** Load data from a NANO core method and reload on demand. */
export function useRpc<T>(method: string, params: Record<string, unknown> = {}, enabled = true) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(enabled);
  const key = JSON.stringify(params);
  const seq = useRef(0);

  const reload = useCallback(async (silent = false) => {
    if (!enabled) return;
    const my = ++seq.current;
    if (!silent) setLoading(true);
    try {
      const result = await rpc<T>(method, JSON.parse(key));
      if (my === seq.current) {
        setData(result);
        setError(null);
      }
    } catch (e) {
      if (my === seq.current) setError(errorMessage(e));
    } finally {
      if (my === seq.current) setLoading(false);
    }
  }, [method, key, enabled]);

  useEffect(() => {
    reload();
  }, [reload]);

  // Changes downloaded from other computers appear without a manual refresh.
  useEffect(() => onDataChanged(() => reload(true)), [reload]);

  return { data, error, loading, reload, setData };
}

export function useDebounced<T>(value: T, ms = 250): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}

/** Global keyboard shortcut, e.g. useHotkey("F2", openNewSale). */
export function useHotkey(combo: string, handler: (e: KeyboardEvent) => void, enabled = true) {
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    if (!enabled) return;
    const parts = combo.toLowerCase().split("+");
    const key = parts[parts.length - 1];
    const want = { ctrl: parts.includes("ctrl"), alt: parts.includes("alt"), shift: parts.includes("shift") };
    const fn = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== key && e.code.toLowerCase() !== key) return;
      if (e.ctrlKey !== want.ctrl || e.altKey !== want.alt || e.shiftKey !== want.shift) return;
      e.preventDefault();
      ref.current(e);
    };
    window.addEventListener("keydown", fn);
    return () => window.removeEventListener("keydown", fn);
  }, [combo, enabled]);
}
