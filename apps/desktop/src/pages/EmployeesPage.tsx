import { useEffect, useState } from "react";
import { ChevronDown, KeyRound, Plus } from "lucide-react";
import { Link } from "react-router-dom";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { formatDateTime, formatNumber } from "../lib/format";
import { ROLES, SYNC_STATE } from "../lib/labels";
import { PERMISSION_GROUPS, PERMISSION_LABELS, type Permission } from "../lib/permissions";
import { DataTable } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, ErrorBox, Field, Input, PageHeader, Select, StatusBadge, cx } from "../components/ui";
import { NAV } from "../layout/nav";

interface Catalog { permissions: Permission[]; roles: { role: string; permissions: Permission[] }[] }

const ROLE_HELP: Record<string, string> = {
  admin: "دسترسی کامل به همه بخش‌ها، کاربران، تنظیمات و پشتیبان‌گیری.",
  owner:
    "صاحب دکان: گزارش فروش و گدام، موجودی و ارزش آن، حساب و پول، مصارف و تنظیمات. کار روزانهٔ گدام — تولید، شمارش و کتلاگ — در فهرست او نیست و کاربران را اداره نمی‌کند.",
  sales: "ثبت فاکتور، مشتریان، انتقال مالکیت و پذیرش تعمیر.",
  technician: "آچارکشی و تعمیرات؛ مشاهده مشتریان و فاکتورها بدون ثبت فاکتور.",
  battery_tech: "فهرست تعمیر باتری: دیدن مشکلات، ثبت ترمیم و بستن کار.",
  motorcycle_tech: "فهرست تعمیر موترسایکل: دیدن مشکلات، ثبت ترمیم و بستن کار.",
  warehouse:
    "اداره انبار: ثبت قطعه، رسید، شمارش، گزارش تولید، خرید و فروش پرزه. تأیید ارسال به فروشگاه و دیدن سود از او گرفته شده است.",
  counter: "پشت پیشخوان: فروش پرزه، مشتریان و دریافت پول. موجودی را حرکت نمی‌دهد و خرید نمی‌کند.",
};

/**
 * One heading of permissions, folded by default.
 *
 * Thirty-four checkboxes in a flat grid is a wall, and the question being
 * asked is nearly always about one area at a time. The heading carries the
 * count so a folded group still says what it grants, and «همه» grants or
 * removes the whole area at once -- which is how the answer usually comes:
 * "he does the warehouse", not a list of five.
 */
function PermissionGroup({
  group,
  shown,
  editable,
  onSet,
}: {
  group: { title: string; items: Permission[] };
  shown: Set<Permission>;
  editable: boolean;
  onSet: (items: Permission[], on: boolean) => void;
}) {
  const granted = group.items.filter((p) => shown.has(p));
  const all = granted.length === group.items.length;
  // Opened when something is granted, so what a user already has is visible
  // without hunting; a group granting nothing stays out of the way.
  const [open, setOpen] = useState(granted.length > 0);
  return (
    <div className="py-1.5">
      <div className="flex items-center gap-2">
        <button type="button" onClick={() => setOpen((o) => !o)} aria-expanded={open} className="flex flex-1 items-center gap-2 text-start text-sm font-semibold text-slate-700">
          <ChevronDown className={cx("size-4 text-slate-400 transition-transform", !open && "-rotate-90 rtl:rotate-90")} />
          {group.title}
          <Badge tone={all ? "green" : granted.length ? "blue" : "slate"}>
            {formatNumber(granted.length)} از {formatNumber(group.items.length)}
          </Badge>
        </button>
        {editable && (
          <Button size="sm" variant="ghost" onClick={() => onSet(group.items, !all)}>
            {all ? "هیچ‌کدام" : "همه"}
          </Button>
        )}
      </div>
      {open && (
        <div className="grid gap-x-6 ps-6 pt-1 md:grid-cols-2">
          {group.items.map((p) => (
            <label key={p} className={cx("flex items-center gap-2 py-1 text-sm", !editable && "opacity-70")}>
              <input
                type="checkbox"
                className="size-4 accent-brand-600"
                checked={shown.has(p)}
                disabled={!editable}
                onChange={(e) => onSet([p], e.target.checked)}
              />
              {PERMISSION_LABELS[p]}
            </label>
          ))}
        </div>
      )}
    </div>
  );
}

/**
 * Every screen the application has, from the same list the sidebar is built
 * from, with the permission each one needs.
 *
 * The sidebar only shows what the person signed in may open, which is right
 * for working but wrong for administering: someone deciding what a storekeeper
 * should see needs to know what exists, including the screens they are looking
 * at right now and the ones nobody has been granted yet.
 */
function AppMap() {
  const [open, setOpen] = useState<string | null>(null);
  const screens = NAV.reduce((n, g) => n + g.items.length, 0);
  return (
    <Card title="بخش‌های برنامه">
      <p className="mb-2 text-sm text-slate-500">
        {formatNumber(screens)} صفحه در {formatNumber(NAV.length)} بخش — صلاحیت لازم برای هر کدام
      </p>
      <div className="divide-y divide-slate-100">
        {NAV.map((g, gi) => {
          const title = g.title ?? "کار روزانه";
          const isOpen = open === title;
          return (
            <div key={title} className="py-1.5">
              <button type="button" onClick={() => setOpen(isOpen ? null : title)} aria-expanded={isOpen} className="flex w-full items-center gap-2 text-start text-sm font-semibold text-slate-700">
                <ChevronDown className={cx("size-4 text-slate-400 transition-transform", !isOpen && "-rotate-90 rtl:rotate-90")} />
                {title}
                <Badge>{formatNumber(g.items.length)}</Badge>
                {gi === 0 && <span className="text-xs font-normal text-slate-400">همیشه در نوار کنار</span>}
              </button>
              {isOpen && (
                <div className="grid gap-1 ps-6 pt-1 md:grid-cols-2">
                  {g.items.map((item) => (
                    <Link key={item.to} to={item.to} className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-sm hover:bg-slate-50">
                      <item.icon className="size-4 text-slate-400" />
                      <span className="text-slate-700">{item.label}</span>
                      <span className="ms-auto text-xs text-slate-400">
                        {item.perm ? PERMISSION_LABELS[item.perm] : "برای همه"}
                      </span>
                    </Link>
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </Card>
  );
}

function UserForm({ open, user, catalog, onClose, onSaved }: { open: boolean; user: any | null; catalog: Catalog | null; onClose: () => void; onSaved: () => void }) {
  const toast = useToast();
  const { user: me } = useAuth();
  const [f, setF] = useState<any>({});
  const [custom, setCustom] = useState(false);
  const [perms, setPerms] = useState<Set<Permission>>(new Set());
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const roleDefaults = (role: string) => new Set(catalog?.roles.find((r) => r.role === role)?.permissions ?? []);

  useEffect(() => {
    if (!open) return;
    setErr(null);
    const u = user ?? { role: "sales", active: true };
    setF({ ...u, password: "" });
    setCustom(!!user?.custom_permissions);
    setPerms(new Set(user?.effective_permissions ?? roleDefaults(u.role)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, user]);
  const set = (k: string, v: any) => setF((s: any) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const isAdmin = f.role === "admin";
  const shown = isAdmin ? new Set(catalog?.permissions ?? []) : custom ? perms : roleDefaults(f.role);

  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      await rpc("users.save", {
        id: user?.id ?? null,
        username: f.username ?? "",
        full_name: f.full_name ?? "",
        phone: f.phone || null,
        role: f.role,
        active: !!f.active,
        permissions: custom && !isAdmin ? [...perms] : null,
        password: user ? null : f.password,
      });
      toast.success("حساب کارمند ذخیره شد");
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} size="lg" title={user ? `ویرایش حساب ${user.full_name}` : "کارمند جدید"}
      footer={<><Button variant="primary" loading={busy} onClick={save}>ذخیره</Button><Button onClick={onClose}>انصراف</Button></>}>
      <div className="grid gap-4 md:grid-cols-2">
        {err && !err.field && <div className="md:col-span-2"><ErrorBox message={err.message} /></div>}
        <Field label="نام کامل" required error={fe("full_name")}><Input value={f.full_name ?? ""} onChange={(e) => set("full_name", e.target.value)} autoFocus /></Field>
        <Field label="نام کاربری (لاتین)" required error={fe("username")}><Input value={f.username ?? ""} onChange={(e) => set("username", e.target.value)} className="ltr text-left" autoComplete="off" /></Field>
        <Field label="شماره تماس"><Input value={f.phone ?? ""} onChange={(e) => set("phone", e.target.value)} className="ltr text-left" /></Field>
        {!user && <Field label="رمز عبور اولیه" required error={fe("password")} hint="حداقل ۸ حرف شامل حرف و عدد؛ کارمند در اولین ورود آن را تغییر می‌دهد">
          <Input type="password" value={f.password ?? ""} onChange={(e) => set("password", e.target.value)} className="ltr text-left" autoComplete="new-password" />
        </Field>}
        <Field label="نقش" error={fe("role")}>
          <Select value={f.role} onChange={(e) => { set("role", e.target.value); if (!custom) setPerms(roleDefaults(e.target.value)); }}>
            {Object.entries(ROLES).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        </Field>
        <Field label="وضعیت حساب">
          <Select value={f.active ? "1" : "0"} onChange={(e) => set("active", e.target.value === "1")} disabled={user?.id === me?.id}>
            <option value="1">فعال</option>
            <option value="0">غیرفعال (اجازه ورود ندارد)</option>
          </Select>
        </Field>
        <p className="md:col-span-2 text-sm text-slate-500">{ROLE_HELP[f.role]}</p>
      </div>
      <div className="mt-5 rounded-xl border border-slate-200 p-4">
        <div className="mb-3 flex items-center justify-between">
          <div className="font-semibold text-slate-700">صلاحیت‌ها</div>
          {!isAdmin && (
            <label className="flex items-center gap-2 text-sm">
              <input type="checkbox" className="size-4 accent-brand-600" checked={custom} onChange={(e) => { setCustom(e.target.checked); if (!e.target.checked) setPerms(roleDefaults(f.role)); }} />
              صلاحیت‌های سفارشی
            </label>
          )}
        </div>
        {isAdmin && <p className="mb-3 text-sm text-slate-500">مدیر همیشه همه صلاحیت‌ها را دارد.</p>}
        <div className="divide-y divide-slate-100">
          {PERMISSION_GROUPS.map((g) => (
            <PermissionGroup
              key={g.title}
              group={g}
              shown={shown}
              editable={custom && !isAdmin}
              onSet={(items, on) =>
                setPerms((s) => {
                  const n = new Set(s);
                  for (const p of items) (on ? n.add(p) : n.delete(p));
                  return n;
                })
              }
            />
          ))}
        </div>
      </div>
      {user && <p className="mt-3 text-xs text-slate-500">تغییر نقش، صلاحیت یا غیرفعال‌سازی، جلسه‌های باز این کارمند را در این کمپیوتر می‌بندد. کمپیوترهای دیگر پس از همگام‌سازی تغییر را دریافت می‌کنند.</p>}
    </Modal>
  );
}

function ResetPassword({ user, onClose }: { user: any | null; onClose: () => void }) {
  const toast = useToast();
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setPw(""); setPw2(""); setErr(null); }, [user]);
  const save = async () => {
    if (pw !== pw2) return setErr("رمزها یکسان نیستند");
    setBusy(true);
    try {
      await rpc("users.reset_password", { id: user.id, new_password: pw });
      toast.success("رمز عبور بازنشانی شد. کارمند در ورود بعدی باید آن را تغییر دهد.");
      onClose();
    } catch (e: any) {
      setErr(e.message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open={!!user} onClose={onClose} size="sm" title={`بازنشانی رمز ${user?.full_name ?? ""}`}
      footer={<><Button variant="primary" loading={busy} disabled={!pw} onClick={save}>بازنشانی</Button><Button onClick={onClose}>انصراف</Button></>}>
      <div className="space-y-4">
        <ErrorBox message={err} />
        <Field label="رمز عبور جدید" hint="حداقل ۸ حرف شامل حرف و عدد"><Input type="password" value={pw} onChange={(e) => setPw(e.target.value)} className="ltr text-left" autoComplete="new-password" autoFocus /></Field>
        <Field label="تکرار رمز عبور"><Input type="password" value={pw2} onChange={(e) => setPw2(e.target.value)} className="ltr text-left" autoComplete="new-password" /></Field>
      </div>
    </Modal>
  );
}

export default function EmployeesPage() {
  const { data, loading, error, reload } = useRpc<any[]>("users.list");
  const { data: catalog } = useRpc<Catalog>("permissions.catalog");
  const [edit, setEdit] = useState<{ user: any | null } | null>(null);
  const [reset, setReset] = useState<any | null>(null);
  return (
    <div>
      <PageHeader title="کاربران و دسترسی‌ها" subtitle={data ? `${formatNumber(data.filter((u) => u.active).length)} حساب فعال` : undefined}
        actions={<Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEdit({ user: null })}>کاربر جدید</Button>} />
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => setEdit({ user: r })} rowClassName={(r) => (!r.active ? "opacity-60" : undefined)} columns={[
        { key: "full_name", header: "نام", render: (r) => <span className="font-medium">{r.full_name}</span> },
        { key: "username", header: "نام کاربری", render: (r) => <span className="ltr">{r.username}</span> },
        { key: "phone", header: "تلفن", render: (r) => <span className="ltr">{r.phone ?? ""}</span> },
        { key: "role", header: "نقش", render: (r) => <span className="flex gap-1"><Badge tone={r.role === "admin" ? "violet" : "blue"}>{ROLES[r.role] ?? r.role}</Badge>{r.custom_permissions && <Badge>سفارشی</Badge>}</span> },
        { key: "active", header: "وضعیت", render: (r) => r.active ? <Badge tone="green">فعال</Badge> : <Badge tone="red">غیرفعال</Badge> },
        { key: "must_change_password", header: "رمز", render: (r) => r.must_change_password ? <Badge tone="amber">باید تغییر کند</Badge> : "" },
        { key: "updated_at", header: "آخرین تغییر", render: (r) => formatDateTime(r.updated_at) },
        { key: "sync_state", header: "همگام", render: (r) => <StatusBadge map={SYNC_STATE} value={r.sync_state} /> },
        { key: "x", header: "", sortable: false, render: (r) => <Button size="sm" variant="ghost" icon={<KeyRound className="size-4" />} onClick={(e) => { e.stopPropagation(); setReset(r); }}>رمز</Button> },
      ]} />
      <div className="mt-6">
        <AppMap />
      </div>
      <UserForm open={!!edit} user={edit?.user ?? null} catalog={catalog} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); }} />
      <ResetPassword user={reset} onClose={() => setReset(null)} />
    </div>
  );
}
