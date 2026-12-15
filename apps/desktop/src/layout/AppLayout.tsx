import { useEffect, useState } from "react";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";
import {
  AlertTriangle, ArrowLeftRight, BarChart3, BatteryCharging, Bike, Boxes, Calculator, ChevronDown,
  ClipboardList, Cloud, CloudOff, Factory, FileText, HandCoins, KeyRound, LayoutDashboard, LogOut,
  Package, Receipt, RefreshCw, ScrollText, Settings, ShoppingBag, ShoppingCart, Tags, Truck, UserCog,
  Users, Wrench,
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

type NavGroup = { title?: string; items: NavItem[] };

/**
 * One window for the whole business, so the sidebar carries both halves.
 *
 * Twenty-eight screens will not sit in a flat list legibly, so everything but
 * the daily work is behind a heading that folds away. The first group has no
 * title and never folds: those are the screens someone opens all day.
 */
const NAV: NavGroup[] = [
  {
    items: [
      { to: "/", label: "فاکتور جدید", icon: Receipt, perm: "sales.create", end: true },
      { to: "/invoices", label: "فاکتورها", icon: FileText, perm: "sales.view" },
      { to: "/customers", label: "مشتریان", icon: Users, perm: "customers.view" },
      { to: "/dashboard", label: "داشبورد", icon: LayoutDashboard },
    ],
  },
  {
    title: "تعمیرات",
    items: [
      { to: "/repairs/motorcycle", label: "تعمیر موترسایکل", icon: Bike, perm: "repairs.view" },
      { to: "/repairs/battery", label: "تعمیر باتری", icon: BatteryCharging, perm: "repairs.view" },
    ],
  },
  {
    title: "گدام",
    items: [
      { to: "/stock", label: "موجودی", icon: Boxes, perm: "stock.view" },
      { to: "/movements", label: "حرکات انبار", icon: ArrowLeftRight, perm: "stock.view" },
      { to: "/production", label: "تولید روزانه", icon: Factory, perm: "stock.view" },
      { to: "/transfers", label: "ارسال به فروشگاه", icon: Truck, perm: "stock.view" },
      { to: "/counts", label: "شمارش انبار", icon: ClipboardList, perm: "stock.count" },
    ],
  },
  {
    // The motorcycles arrive from China in pieces, so parts for building and
    // parts for selling are two catalogs over one list.
    title: "کتلاگ پرزه",
    items: [
      { to: "/parts", label: "قطعات فروشگاه", icon: Package, perm: "parts.view" },
      { to: "/assembly-parts", label: "قطعات مونتاژ", icon: Wrench, perm: "parts.view" },
      { to: "/motorcycles", label: "موترسایکل‌ها", icon: Bike, perm: "parts.view" },
      { to: "/catalog", label: "دسته‌بندی و برند", icon: Tags, perm: "parts.view" },
    ],
  },
  {
    title: "فروش و خرید پرزه",
    items: [
      { to: "/parts-sales", label: "فروش پرزه", icon: ShoppingBag, perm: "parts_sales.view" },
      { to: "/purchases", label: "خرید و رسید", icon: ShoppingCart, perm: "purchasing.view" },
      { to: "/suppliers", label: "تأمین‌کنندگان", icon: Truck, perm: "purchasing.view" },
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
    title: "گزارش‌ها",
    items: [
      { to: "/reports", label: "گزارش فروش", icon: BarChart3, perm: "reports.view" },
      { to: "/stock-reports", label: "گزارش گدام", icon: BarChart3, perm: "stock_reports.view" },
      { to: "/stock-dashboard", label: "داشبورد گدام", icon: LayoutDashboard, perm: "stock.view" },
    ],
  },
  {
    title: "مدیریت",
    items: [
      { to: "/users", label: "کاربران و دسترسی", icon: UserCog, perm: "users.manage" },
      { to: "/audit", label: "گزارش رویدادها", icon: ScrollText, perm: "audit.view" },
      { to: "/sync", label: "همگام‌سازی", icon: RefreshCw },
      { to: "/settings", label: "تنظیمات", icon: Settings },
    ],
  },
];

const NAV_OPEN_KEY = "nano.nav.closed";

/** Headings the person has folded away, remembered between sessions. */
function readClosed(): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(NAV_OPEN_KEY) ?? "[]") as string[]);
  } catch {
    return new Set();
  }
}

export interface SyncStatus {
  device: { code: string; registered: boolean; server_url: string | null; name: string ; server_built_in?: boolean };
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

/**
 * One heading and its screens.
 *
 * A folded heading opens by itself while one of its screens is the one being
 * looked at, so arriving by a link or a redirect never leaves the person
 * staring at a sidebar that does not show where they are. Folding is a
 * preference, not state the page depends on: the links underneath still exist
 * and the routes still work.
 */
function NavSection({
  group,
  can,
  closed,
  onToggle,
}: {
  group: NavGroup;
  can: (p: Permission) => boolean;
  closed: Set<string>;
  onToggle: (title: string) => void;
}) {
  const { pathname } = useLocation();
  const items = group.items.filter((i) => !i.perm || can(i.perm));
  if (!items.length) return null;
  // A group with no heading is the daily work and never folds.
  if (!group.title) {
    return <div className="mb-3">{items.map((item) => <NavItemLink key={item.to} item={item} />)}</div>;
  }
  const holdsCurrent = items.some((i) => pathname === i.to || pathname.startsWith(i.to + "/"));
  const open = holdsCurrent || !closed.has(group.title);
  return (
    <div className="mb-1">
      <button
        type="button"
        onClick={() => onToggle(group.title!)}
        aria-expanded={open}
        className="flex w-full items-center gap-2 rounded-lg px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-slate-500 transition-colors hover:text-slate-300"
      >
        <ChevronDown className={cx("size-3.5 transition-transform", !open && "-rotate-90 rtl:rotate-90")} />
        {group.title}
      </button>
      {open && <div className="mb-2">{items.map((item) => <NavItemLink key={item.to} item={item} />)}</div>}
    </div>
  );
}

function NavItemLink({ item }: { item: NavItem }) {
  return (
    <NavLink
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
      {item.to === "/" && <span className="ms-auto"><Kbd>F2</Kbd></span>}
    </NavLink>
  );
}

export default function AppLayout({ status }: { status: AppStatus }) {
  const { user, can, logout } = useAuth();
  const navigate = useNavigate();
  const [pwOpen, setPwOpen] = useState(false);
  const [clock, setClock] = useState(new Date());
  const [closed, setClosed] = useState<Set<string>>(readClosed);
  const toggleGroup = (title: string) =>
    setClosed((prev) => {
      const next = new Set(prev);
      if (!next.delete(title)) next.add(title);
      localStorage.setItem(NAV_OPEN_KEY, JSON.stringify([...next]));
      return next;
    });
  useEffect(() => {
    const t = setInterval(() => setClock(new Date()), 30_000);
    return () => clearInterval(t);
  }, []);
  useHotkey("F2", () => can("sales.create") && navigate("/"));
  useHotkey("F3", () => can("sales.view") && navigate("/invoices"));
  useHotkey("F4", () => can("customers.view") && navigate("/customers"));
  useHotkey("ctrl+l", () => logout());
  if (!user) return null;
  return (
    <div className="flex h-full">
      <aside className="flex w-64 shrink-0 flex-col bg-ink text-slate-300">
        <div className="flex items-center gap-3 px-5 py-5">
          <img src="/nano-logo.svg" alt="" className="size-10" />
          <div>
            <div className="text-lg font-extrabold tracking-wide text-white ltr">NANO</div>
            <div className="text-xs text-slate-400">{status.store_name}</div>
          </div>
        </div>
        <nav className="flex-1 overflow-y-auto px-3 pb-4">
          {NAV.map((group, gi) => (
            <NavSection key={group.title ?? gi} group={group} can={can} closed={closed} onToggle={toggleGroup} />
          ))}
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
