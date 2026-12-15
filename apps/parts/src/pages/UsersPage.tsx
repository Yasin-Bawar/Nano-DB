import { useEffect, useState } from "react";
import { KeyRound, Plus } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { formatDateTime, formatNumber } from "../lib/format";
import { ROLES, SYNC_STATE } from "../lib/labels";
import { PERMISSION_GROUPS, PERMISSION_LABELS, type Permission } from "../lib/permissions";
import { DataTable } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, ErrorBox, Field, Input, PageHeader, Select, StatusBadge, cx } from "../components/ui";

interface Catalog { permissions: Permission[]; roles: { role: string; permissions: Permission[] }[] }

const ROLE_HELP: Record<string, string> = {
  admin: "دسترسی کامل: تأیید ارسال به فروشگاه، حسابداری، کاربران، تنظیمات و پشتیبان‌گیری.",
  warehouse:
    "اداره انبار: ثبت قطعه، رسید، شمارش، گزارش تولید، خرید و فروش پرزه. تأیید ارسال به فروشگاه و دیدن سود از او گرفته شده است.",
  counter: "پشت پیشخوان: فروش پرزه، مشتریان و دریافت پول. موجودی را حرکت نمی‌دهد و خرید نمی‌کند.",
};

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
    const u = user ?? { role: "warehouse", active: true };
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
        <div className="grid gap-4 md:grid-cols-3">
          {PERMISSION_GROUPS.map((g) => (
            <div key={g.title}>
              <div className="mb-2 text-xs font-semibold text-slate-500">{g.title}</div>
              {g.items.map((p) => (
                <label key={p} className={cx("flex items-center gap-2 py-1 text-sm", (!custom || isAdmin) && "opacity-70")}>
                  <input type="checkbox" className="size-4 accent-brand-600" checked={shown.has(p)} disabled={!custom || isAdmin}
                    onChange={(e) => setPerms((s) => { const n = new Set(s); if (e.target.checked) n.add(p); else n.delete(p); return n; })} />
                  {PERMISSION_LABELS[p]}
                </label>
              ))}
            </div>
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

export default function UsersPage() {
  const { data, loading, error, reload } = useRpc<any[]>("users.list");
  const { data: catalog } = useRpc<Catalog>("permissions.catalog");
  const [edit, setEdit] = useState<{ user: any | null } | null>(null);
  const [reset, setReset] = useState<any | null>(null);
  return (
    <div>
      <PageHeader title="کاربران و دسترسی‌ها" subtitle={data ? `${formatNumber(data.filter((u) => u.active).length)} حساب فعال` : undefined}
        actions={<Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEdit({ user: null })}>کارمند جدید</Button>} />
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
      <UserForm open={!!edit} user={edit?.user ?? null} catalog={catalog} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); }} />
      <ResetPassword user={reset} onClose={() => setReset(null)} />
    </div>
  );
}
