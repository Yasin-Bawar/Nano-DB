import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { onAuthError, rpc, setToken } from "../lib/api";
import { can as canFn, type Permission, type SessionUser } from "../lib/permissions";

interface AuthState {
  user: SessionUser | null;
  /** Set when the session expired: the lock screen is shown. */
  locked: { username: string; reason: string } | null;
  login: (username: string, password: string) => Promise<SessionUser>;
  logout: () => Promise<void>;
  can: (p: Permission) => boolean;
  refreshUser: () => Promise<void>;
}

/** Exported so a test can mount a page with a signed-in user. */
export const AuthContext = createContext<AuthState | null>(null);
const Ctx = AuthContext;

const ACTIVITY_PING_MS = 60_000;
const CHECK_MS = 20_000;

export function AuthProvider({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<SessionUser | null>(null);
  const [locked, setLocked] = useState<AuthState["locked"]>(null);
  const lastActivity = useRef(Date.now());
  const lastPing = useRef(Date.now());

  const login = useCallback(async (username: string, password: string) => {
    const r = await rpc<{ token: string; user: SessionUser }>("auth.login", { username, password });
    setToken(r.token);
    setUser(r.user);
    setLocked(null);
    lastPing.current = Date.now();
    return r.user;
  }, []);

  const logout = useCallback(async () => {
    try {
      await rpc("auth.logout");
    } catch {
      /* already expired */
    }
    setToken(null);
    setUser(null);
    setLocked(null);
  }, []);

  const refreshUser = useCallback(async () => {
    const me = await rpc<SessionUser>("auth.me");
    setUser((u) => (u ? { ...me, must_change_password: false } : u));
  }, []);

  // Session expiry reported by any backend call → lock the screen.
  useEffect(
    () =>
      onAuthError((err) => {
        setToken(null);
        setUser((u) => {
          if (u) setLocked({ username: u.username, reason: err.message });
          return null;
        });
      }),
    [],
  );

  // Keep the backend idle timer in step with real keyboard/mouse activity
  // and detect expiry even when the user is not clicking anything.
  useEffect(() => {
    if (!user) return;
    const mark = () => (lastActivity.current = Date.now());
    const events = ["mousedown", "keydown", "wheel", "mousemove"];
    events.forEach((e) => window.addEventListener(e, mark, { passive: true }));
    const timer = setInterval(async () => {
      try {
        if (lastActivity.current > lastPing.current && Date.now() - lastPing.current > ACTIVITY_PING_MS) {
          lastPing.current = Date.now();
          await rpc("auth.me");
        } else {
          await rpc("auth.check");
        }
      } catch {
        /* handled by onAuthError */
      }
    }, CHECK_MS);
    return () => {
      events.forEach((e) => window.removeEventListener(e, mark));
      clearInterval(timer);
    };
  }, [user]);

  const can = useCallback((p: Permission) => canFn(user, p), [user]);

  return <Ctx.Provider value={{ user, locked, login, logout, can, refreshUser }}>{children}</Ctx.Provider>;
}

export function useAuth() {
  const v = useContext(Ctx);
  if (!v) throw new Error("useAuth outside AuthProvider");
  return v;
}
