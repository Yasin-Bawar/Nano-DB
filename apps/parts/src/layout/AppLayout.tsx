import { useEffect, useState } from "react";
import { NavLink, Outlet, useNavigate } from "react-router-dom";
import {
  AlertTriangle, ArrowLeftRight, BarChart3, Bike, Boxes, Calculator, ClipboardList, Cloud, CloudOff, Factory,
  HandCoins, KeyRound, LayoutDashboard, LogOut, Package, Receipt, RefreshCw, ScrollText, Settings, ShoppingBag,
  ShoppingCart, Truck, Users, UserCog, Wrench,
} from "lucide-react";
import type { AppStatus } from "../App";
import { useAuth } from "../context/AuthContext";
import type { Permission } from "../lib/permissions";
import { useHotkey } from "../lib/hooks";
import { rpc } from "../lib/api";
import { faDigits, relativeTime } from "../lib/format";
import { ROLES } from "../lib/labels";
import { Kbd, cx } from "../components/ui";
import { useToast } from "../components/Toast";
import { ChangePasswordModal } from "../pages/ChangePasswordModal";
import { UpdatePrompt } from "../components/UpdatePrompt";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "../lib/api";

type NavItem = { to: string; label: string; icon: React.ElementType; perm?: Permission; end?: boolean };

const NAV: { title?: string; items: NavItem[] }[] = [
  {
    items: [
      { to: "/", label: "داشبورد", icon: LayoutDashboard, end: true },
      { to: "/stock", label: "موجودی", icon: Boxes, perm: "stock.view" },
      // The daily job: what left the store house and who took it.
      { to: "/movements", label: "حرکات انبار", icon: ArrowLeftRight, perm: "stock.view" },
    ],
  },
  {
    // Two catalogs' worth of screens over one catalog: the motorcycles come
    // from China in pieces, so parts for building and parts for selling are
    // kept apart.
    title: "کتلاگ",
    items: [
      { to: "/parts", label: "قطعات فروشگاه", icon: Package, perm: "parts.view" },
      { to: "/assembly-parts", label: "قطعات مونتاژ", icon: Wrench, perm: "parts.view" },
      { to: "/motorcycles", label: "موترسایکل‌ها", icon: Bike, perm: "parts.view" },
    ],
  },
  {
    title: "کار روزانه",
    items: [
      { to: "/production", label: "تولید روزانه", icon: Factory, perm: "stock.view" },
      { to: "/transfers", label: "ارسال به فروشگاه", icon: Truck, perm: "stock.view" },
      { to: "/sales", label: "فروش پرزه", icon: ShoppingBag, perm: "parts_sales.view" },
      { to: "/customers", label: "مشتریان", icon: Users, perm: "customers.view" },
    ],
  },
  {
    title: "خرید",
    items: [
      { to: "/purchases", label: "خرید و رسید", icon: ShoppingCart, perm: "purchasing.view" },
      { to: "/suppliers", label: "تأمین‌کنندگان", icon: ShoppingCart, perm: "purchasing.view" },
    ],
  },
  {
    title: "حساب و پول",
    items: [
      { to: "/payments", label: "دریافت و پرداخت", icon: HandCoins, perm: "payments.view" },
      { to: "/expenses", label: "مصارف", icon: Receipt, perm: "expenses.view" },
      { to: "/accounting", label: "حسابداری", icon: Calculator, perm: "accounting.view" },
    ],
  },
  {
    title: "مدیریت",
    items: [
      { to: "/counts", label: "شمارش انبار", icon: ClipboardList, perm: "stock.count" },
      { to: "/reports", label: "گزارش‌ها", icon: BarChart3, perm: "stock_reports.view" },
      { to: "/users", label: "کاربران", icon: UserCog, perm: "users.manage" },
      { to: "/audit", label: "گزارش رویدادها", icon: ScrollText, perm: "audit.view" },
      { to: "/sync", label: "همگام‌سازی", icon: RefreshCw },
      { to: "/settings", label: "تنظیمات", icon: Settings },
    ],
  },
];

export interface SyncStatus {
  device: { code: string; registered: boolean; server_url: string | null; name: string };
  pending_groups: number;
  conflicts: number;
  last_sync_at: string | null;
  online: boolean | null;
  running: boolean;
  last_error: string | null;
  last_error_code: string | null;
}

function SyncIndicator() {
  const [s, setS] = useState<SyncStatus | null>(null);
  const navigate = useNavigate();
  const toast = useToast();
  const load = () => rpc<SyncStatus>("sync.status").then(setS).catch(() => {});
  useEffect(() => {
    load();
    const t = setInterval(load, 15_000);
    let un: (() => void) | undefined;
    if (isTauri()) listen("sync-status", load).then((f) => (un = f));
    return () => {
      clearInterval(t);
      un?.();
    };
  }, []);
  const syncNow = async () => {
    if (!s?.device.registered) return navigate("/sync");
    try {
      await rpc("sync.run");
      toast.success("همگام‌سازی انجام شد");
    } catch (e: any) {
      toast.error(e.message);
    }
    load();
  };
  useHotkey("F8", syncNow);
  if (!s) return null;
  const registered = s.device.registered;
  const offline = registered && s.online === false;
  const label = !registered
    ? "حالت محلی (بدون سرور)"
    : s.running
      ? "در حال همگام‌سازی..."
      : offline
        ? "آفلاین — اطلاعات محلی ذخیره می‌شود"
        : s.conflicts > 0
          ? `${faDigits(s.conflicts)} تعارض نیاز به بررسی`
          : s.pending_groups > 0
            ? `${faDigits(s.pending_groups)} تغییر در انتظار ارسال`
            : "همگام با سرور";
  return (
    <button
      onClick={syncNow}
      title={`آخرین همگام‌سازی: ${relativeTime(s.last_sync_at)}${s.last_error ? `\n${s.last_error}` : ""}\nF8 برای همگام‌سازی`}
      className={cx(
        "flex items-center gap-2 rounded-lg px-3 py-1.5 text-xs font-medium ring-1 ring-inset",
        !registered && "bg-slate-100 text-slate-600 ring-slate-200",
        registered && offline && "bg-amber-50 text-amber-800 ring-amber-200",
        registered && !offline && s.conflicts > 0 && "bg-red-50 text-red-700 ring-red-200",
        registered && !offline && s.conflicts === 0 && "bg-emerald-50 text-emerald-700 ring-emerald-200",
      )}
    >
      {s.running ? <RefreshCw className="size-3.5 animate-spin" /> : offline || !registered ? <CloudOff className="size-3.5" /> : s.conflicts > 0 ? <AlertTriangle className="size-3.5" /> : <Cloud className="size-3.5" />}
      {label}
    </button>
  );
}

export default function AppLayout({ status }: { status: AppStatus }) {
  const { user, can, logout } = useAuth();
  const navigate = useNavigate();
  const [pwOpen, setPwOpen] = useState(false);
  const [clock, setClock] = useState(new Date());
  useEffect(() => {
    const t = setInterval(() => setClock(new Date()), 30_000);
    return () => clearInterval(t);
  }, []);
  // The three screens the store keeper uses all day.
  useHotkey("F2", () => can("stock.move") && navigate("/transfers"));
  useHotkey("F3", () => can("parts.view") && navigate("/parts"));
  useHotkey("F4", () => can("stock.view") && navigate("/stock"));
  useHotkey("ctrl+l", () => logout());
  if (!user) return null;
  return (
    <div className="flex h-full">
      <aside className="flex w-64 shrink-0 flex-col bg-ink text-slate-300">
        <div className="flex items-center gap-3 px-5 py-5">
          <img src="/nano-logo.svg" alt="" className="size-10" />
          <div>
            <div className="text-lg font-extrabold tracking-wide text-white ltr">NANO Parts</div>
            <div className="text-xs text-slate-400">{status.store_name}</div>
          </div>
        </div>
        <nav className="flex-1 overflow-y-auto px-3 pb-4">
          {NAV.map((group, gi) => {
            const items = group.items.filter((i) => !i.perm || can(i.perm));
            if (!items.length) return null;
            return (
              <div key={gi} className="mb-3">
                {group.title && <div className="px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-slate-500">{group.title}</div>}
                {items.map((item) => (
                  <NavLink
                    key={item.to}
                    to={item.to}
                    end={item.end}
                    className={({ isActive }) =>
                      cx(
                        "mb-0.5 flex items-center gap-3 rounded-lg px-3 py-2 text-sm transition-colors",
                        isActive ? "bg-brand-600 text-white shadow" : "hover:bg-white/5 hover:text-white",
                      )
                    }
                  >
                    <item.icon className="size-4.5" />
                    {item.label}
                    {item.to === "/transfers" && <span className="ms-auto"><Kbd>F2</Kbd></span>}
                    {item.to === "/parts" && <span className="ms-auto"><Kbd>F3</Kbd></span>}
                    {item.to === "/stock" && <span className="ms-auto"><Kbd>F4</Kbd></span>}
                  </NavLink>
                ))}
              </div>
            );
          })}
        </nav>
        <div className="border-t border-white/10 px-5 py-3 text-[11px] text-slate-500">
          نسخه <span className="ltr">{status.version}</span> · دستگاه <span className="ltr">{status.device.code}</span>
        </div>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center justify-between border-b border-slate-200 bg-white px-6">
          <SyncIndicator />
          <div className="flex items-center gap-4">
            <span className="text-sm text-slate-500 num">
              {new Intl.DateTimeFormat("fa-AF-u-ca-persian", { weekday: "long" }).format(clock)}، {faDigits(`${String(clock.getHours()).padStart(2, "0")}:${String(clock.getMinutes()).padStart(2, "0")}`)}
            </span>
            <div className="h-6 w-px bg-slate-200" />
            <div className="text-end">
              <div className="text-sm font-semibold text-slate-800">{user.full_name}</div>
              <div className="text-xs text-slate-500">{ROLES[user.role] ?? user.role}</div>
            </div>
            <button onClick={() => setPwOpen(true)} className="rounded-lg p-2 text-slate-500 hover:bg-slate-100" title="تغییر رمز عبور">
              <KeyRound className="size-4.5" />
            </button>
            <button onClick={() => logout()} className="rounded-lg p-2 text-slate-500 hover:bg-red-50 hover:text-red-600" title="خروج (Ctrl+L)">
              <LogOut className="size-4.5" />
            </button>
          </div>
        </header>
        <main className="min-h-0 flex-1 overflow-y-auto p-6">
          <Outlet />
        </main>
      </div>
      <ChangePasswordModal open={pwOpen || !!user.must_change_password} forced={!!user.must_change_password} onClose={() => setPwOpen(false)} />
      <UpdatePrompt />
    </div>
  );
}
