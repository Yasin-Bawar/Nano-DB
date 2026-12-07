import { useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, CloudOff, Link2, Radio, RefreshCw, Server } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { useAuth } from "../context/AuthContext";
import { isTauri, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { formatDateTime, formatNumber, relativeTime } from "../lib/format";
import { ENTITY_LABELS } from "../lib/labels";
import type { SyncStatus } from "../layout/AppLayout";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, ErrorBox, Field, Input, InfoRow, Kbd, PageHeader, Select, Tabs } from "../components/ui";
import { ServerSettings, serverParams, type ServerInfo, type ServerParams } from "../components/ServerSettings";

/** Fields to hide in the side-by-side comparison. */
const META = new Set(["created_at", "created_by", "updated_by", "origin_device", "sync_state", "server_seq", "password_hash", "password_bcrypt"]);

function show(v: unknown) {
  if (v === null || v === undefined || v === "") return <span className="text-slate-300">—</span>;
  if (typeof v === "boolean") return v ? "بلی" : "خیر";
  return String(v);
}

function ConflictCard({ c, onResolved }: { c: any; onResolved: () => void }) {
  const toast = useToast();
  const [confirm, setConfirm] = useState<"mine" | "server" | null>(null);
  const local: any[] = c.local_rows ?? [];
  const server: any[] = c.server_rows ?? [];
  const resolved = !!c.resolved_at;
  return (
    <Card className={resolved ? "opacity-70" : ""} title={
      <span className="flex items-center gap-2">
        <AlertTriangle className={`size-5 ${c.kind === "rejected" ? "text-red-500" : "text-amber-500"}`} />
        {c.kind === "rejected" ? "تغییر توسط سرور رد شد" : "تعارض ویرایش همزمان"}
        <span className="text-xs font-normal text-slate-500">{formatDateTime(c.created_at)}</span>
      </span>}
      actions={resolved ? <Badge tone="slate">حل شده: {c.resolution === "mine" ? "نسخه این کمپیوتر" : "نسخه سرور"} — {c.resolved_by}</Badge> : undefined}>
      {c.message && <p className="mb-3 rounded-lg bg-amber-50 p-2 text-sm text-amber-900">{c.message}</p>}
      <div className="space-y-4">
        {local.map((ch) => {
          const srv = server.find((s) => s.entity === ch.entity && s.row?.id === ch.id)?.row;
          const keys = [...new Set([...Object.keys(ch.row ?? {}), ...Object.keys(srv ?? {})])].filter((k) => !META.has(k));
          const diff = keys.filter((k) => JSON.stringify(ch.row?.[k]) !== JSON.stringify(srv?.[k]));
          return (
            <div key={ch.entity + ch.id} className="overflow-hidden rounded-lg border border-slate-200">
              <div className="bg-slate-50 px-3 py-2 text-sm font-medium">{ENTITY_LABELS[ch.entity] ?? ch.entity} <span className="ltr text-xs text-slate-400">{ch.id.slice(0, 8)}</span>
                {!srv && <span className="ms-2 text-xs text-slate-500">(در سرور وجود ندارد)</span>}</div>
              {diff.length > 0 && srv ? (
                <table className="w-full text-sm">
                  <thead className="text-xs text-slate-500"><tr><th className="px-3 py-1 text-start">فیلد</th><th className="px-3 py-1 text-start">این کمپیوتر</th><th className="px-3 py-1 text-start">سرور (کمپیوتر دیگر)</th></tr></thead>
                  <tbody>
                    {diff.map((k) => (
                      <tr key={k} className="border-t border-slate-100">
                        <td className="px-3 py-1 text-slate-500 ltr text-right">{k}</td>
                        <td className="px-3 py-1 font-medium text-brand-800">{show(ch.row?.[k])}</td>
                        <td className="px-3 py-1 font-medium text-violet-800">{show(srv[k])}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              ) : <p className="px-3 py-2 text-xs text-slate-500">{srv ? "تفاوتی در محتوا نیست." : "این مورد فقط در این کمپیوتر ثبت شده است."}</p>}
            </div>
          );
        })}
      </div>
      {!resolved && (
        <div className="mt-4 flex flex-wrap gap-2">
          <Button variant="primary" onClick={() => setConfirm("server")}>پذیرش نسخه سرور</Button>
          <Button onClick={() => setConfirm("mine")}>نگهداری نسخه این کمپیوتر</Button>
        </div>
      )}
      <ConfirmDialog open={!!confirm} title="حل تعارض" confirmLabel="تأیید"
        message={confirm === "server"
          ? "نسخه سرور جایگزین نسخه این کمپیوتر می‌شود. اگر موردی فقط در این کمپیوتر وجود داشته باشد، پنهان می‌شود ولی محتوای کامل آن در همین سابقه تعارض باقی می‌ماند."
          : "نسخه این کمپیوتر دوباره به سرور ارسال می‌شود و پس از بررسی، جایگزین نسخه سرور می‌گردد. اگر قانون تجاری (مثلاً فروش دوباره یک بایسکل) نقض شود، سرور دوباره آن را رد می‌کند."}
        onClose={() => setConfirm(null)}
        onConfirm={async () => {
          try {
            await rpc("sync.resolve", { id: c.id, resolution: confirm });
            toast.success("تعارض حل شد");
            setConfirm(null);
            onResolved();
          } catch (e: any) { toast.error(e.message); }
        }} />
    </Card>
  );
}

interface Shop {
  id: string;
  name: string;
  city: string | null;
}

function RegisterDevice({ server, onDone }: { server?: ServerInfo; onDone: () => void }) {
  const toast = useToast();
  const [srv, setSrv] = useState<ServerParams>({});
  const [mode, setMode] = useState<"new" | "existing">(server?.shop_id ? "existing" : "new");
  const [signupCode, setSignupCode] = useState("");
  const [city, setCity] = useState("");
  const [shops, setShops] = useState<Shop[] | null>(null);
  const [shopId, setShopId] = useState(server?.shop_id ?? "");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const loadShops = async () => {
    setErr(null);
    try {
      setShops(await rpc<Shop[]>("setup.list_shops", { ...serverParams(srv) }));
    } catch (e: any) {
      setErr(e.code === "NETWORK" ? "اتصال به پایگاه داده آنلاین برقرار نشد. انترنت را بررسی کنید." : e.message);
    }
  };
  useEffect(() => {
    if (mode === "existing" && server?.configured && !shops) loadShops();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode]);
  const submit = async () => {
    setBusy(true);
    setErr(null);
    try {
      await rpc("device.register", mode === "new"
        ? { ...serverParams(srv), signup_code: signupCode, city }
        : { ...serverParams(srv), shop_id: shopId, admin_username: username, admin_password: password });
      toast.success("این کمپیوتر به پایگاه داده آنلاین وصل شد");
      setPassword("");
      setSignupCode("");
      onDone();
    } catch (e: any) {
      setErr(e.code === "NETWORK" ? "اتصال به پایگاه داده آنلاین برقرار نشد. انترنت را بررسی کنید و دوباره تلاش کنید." : e.message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card title={<span className="flex items-center gap-2"><Link2 className="size-5 text-brand-600" />اتصال به پایگاه داده آنلاین</span>}>
      <p className="mb-4 text-sm leading-7 text-slate-600">
        تا زمانی که این کمپیوتر وصل نشود، همه اطلاعات فقط در همین کمپیوتر (به صورت رمزگذاری شده) نگهداری می‌شود.
        پس از اتصال، تغییرات این کمپیوتر بلافاصله ارسال و تغییرات کمپیوترهای دیگر دریافت می‌شود. هیچ اطلاعاتی از این کمپیوتر حذف نمی‌شود.
      </p>
      <form className="grid max-w-2xl gap-4" onSubmit={(e) => { e.preventDefault(); submit(); }}>
        <ErrorBox message={err} />
        <ServerSettings server={server} value={srv} onChange={setSrv} />
        <Tabs value={mode} onChange={setMode} tabs={[{ value: "new", label: "ثبت این فروشگاه (فروشگاه جدید)" }, { value: "existing", label: "اتصال به فروشگاه موجود" }]} />
        {mode === "new" ? <>
          <Field label="کد ثبت فروشگاه" hint="این کد را از مسئول فنی بگیرید."><Input type="password" value={signupCode} onChange={(e) => setSignupCode(e.target.value)} className="ltr text-left" autoComplete="off" /></Field>
          <Field label="شهر"><Input value={city} onChange={(e) => setCity(e.target.value)} /></Field>
        </> : <>
          <Field label="فروشگاه">
            <div className="flex gap-2">
              <Select value={shopId} onChange={(e) => setShopId(e.target.value)} className="flex-1">
                <option value="">انتخاب کنید...</option>
                {(shops ?? []).map((sh) => <option key={sh.id} value={sh.id}>{sh.name}{sh.city ? ` — ${sh.city}` : ""}</option>)}
                {shopId && !shops?.some((sh) => sh.id === shopId) && <option value={shopId}>{server?.shop_name ?? shopId}</option>}
              </Select>
              <Button icon={<RefreshCw className="size-4" />} onClick={loadShops}>دریافت فهرست</Button>
            </div>
          </Field>
          <Field label="نام کاربری مدیر"><Input value={username} onChange={(e) => setUsername(e.target.value)} className="ltr text-left" autoComplete="off" /></Field>
          <Field label="رمز عبور مدیر" hint="رمز فقط برای همین درخواست فرستاده می‌شود و در این کمپیوتر ذخیره نمی‌شود."><Input type="password" value={password} onChange={(e) => setPassword(e.target.value)} className="ltr text-left" autoComplete="off" /></Field>
        </>}
        <div><Button type="submit" variant="primary" loading={busy}>اتصال</Button></div>
      </form>
    </Card>
  );
}

export default function SyncPage() {
  const { can } = useAuth();
  const toast = useToast();
  const manage = can("sync.manage");
  const status = useRpc<SyncStatus & { pending_rows: number; last_report: any; last_attempt_at: string | null }>("sync.status");
  const conflicts = useRpc<any[]>("sync.conflicts", { include_resolved: true }, manage);
  const queue = useRpc<any[]>("sync.queue", {}, manage);
  const [tab, setTab] = useState<"conflicts" | "queue">("conflicts");
  const [running, setRunning] = useState(false);
  const reloadAll = () => { status.reload(); if (manage) { conflicts.reload(); queue.reload(); } };

  useEffect(() => {
    if (!isTauri()) return;
    let un: (() => void) | undefined;
    listen("sync-status", () => reloadAll()).then((f) => (un = f));
    return () => un?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [manage]);

  const run = async () => {
    setRunning(true);
    try {
      const r = await rpc<any>("sync.run");
      if (r.running) toast.info("همگام‌سازی در حال اجرا است");
      else {
        const rep = r.report;
        toast.success(`همگام‌سازی انجام شد: ${formatNumber(rep.applied_groups)} ارسال، ${formatNumber(rep.pulled_rows)} دریافت`);
        if (rep.conflicts + rep.rejected > 0) toast.error(`${formatNumber(rep.conflicts + rep.rejected)} مورد نیاز به بررسی دارد`);
      }
    } catch (e: any) {
      toast.error(e.message);
    } finally {
      setRunning(false);
      reloadAll();
    }
  };

  const [recoverAsk, setRecoverAsk] = useState(false);
  const recover = async () => {
    setRunning(true);
    try {
      const r = await rpc<any>("sync.recover_server_restore");
      toast.success(`${formatNumber(r.queued)} رکورد دوباره به سرور ارسال شد`);
    } catch (e: any) {
      toast.error(e.message);
    } finally {
      setRunning(false);
      setRecoverAsk(false);
      reloadAll();
    }
  };

  const s = status.data;
  const open = (conflicts.data ?? []).filter((c) => !c.resolved_at);
  const resolved = (conflicts.data ?? []).filter((c) => c.resolved_at);
  return (
    <div>
      <PageHeader title="همگام‌سازی" subtitle="ارسال تغییرات این کمپیوتر به پایگاه داده آنلاین و دریافت تغییرات کمپیوترهای دیگر"
        actions={s?.device?.registered && <Button variant="primary" loading={running || s.running} icon={<RefreshCw className="size-4" />} onClick={run}>همگام‌سازی اکنون <Kbd>F8</Kbd></Button>} />
      <ErrorBox message={status.error} />
      {s && (
        <div className="grid gap-4 lg:grid-cols-3">
          <Card title={<span className="flex items-center gap-2"><Server className="size-5 text-slate-400" />این کمپیوتر</span>}>
            <InfoRow label="نام">{s.device.name}</InfoRow>
            <InfoRow label="کد دستگاه"><span className="ltr font-mono">{s.device.code}</span></InfoRow>
            <InfoRow label="فروشگاه">{s.device.registered ? (s.shop_name ?? "—") : <Badge tone="amber">وصل نشده</Badge>}</InfoRow>
            {s.device.registered && <InfoRow label="پایگاه داده آنلاین"><span className="ltr text-xs">{s.device.server_url}</span></InfoRow>}
          </Card>
          <Card title="وضعیت اتصال">
            <div className="mb-2 flex items-center gap-2 text-lg font-semibold">
              {!s.device.registered ? <><CloudOff className="size-6 text-slate-400" />فقط محلی</>
                : s.online === false ? <><CloudOff className="size-6 text-amber-500" />آفلاین</>
                : s.last_error ? <><AlertTriangle className="size-6 text-red-500" />خطا</>
                : <><CheckCircle2 className="size-6 text-emerald-600" />متصل</>}
            </div>
            {s.device.registered && (
              <InfoRow label="به‌روزرسانی لحظه‌ای">
                {s.realtime ? <span className="flex items-center gap-1 text-emerald-700"><Radio className="size-4" />فعال</span>
                  : <span className="text-slate-500">غیرفعال (همگام‌سازی هر دقیقه)</span>}
              </InfoRow>
            )}
            <InfoRow label="آخرین همگام‌سازی موفق">{relativeTime(s.last_sync_at)}</InfoRow>
            {s.last_attempt_at && <InfoRow label="آخرین تلاش">{relativeTime(s.last_attempt_at)}</InfoRow>}
            {s.last_error && <p className="mt-2 rounded bg-red-50 p-2 text-xs text-red-700">{s.last_error}</p>}
            {s.last_error_code === "SERVER_RESTORED" && can("sync.manage") && can("settings.manage") && (
              <Button className="mt-2" variant="danger" loading={running} onClick={() => setRecoverAsk(true)}>ارسال دوباره اطلاعات به سرور</Button>
            )}
          </Card>
          <Card title="صف ارسال">
            <div className="text-3xl font-bold text-slate-800">{formatNumber(s.pending_rows)}</div>
            <div className="text-sm text-slate-500">مورد منتظر ارسال ({formatNumber(s.pending_groups)} عملیات)</div>
            {s.conflicts > 0 && <div className="mt-2 text-sm font-semibold text-red-600">{formatNumber(s.conflicts)} تعارض نیاز به تصمیم دارد</div>}
          </Card>
        </div>
      )}
      <div className="mt-4 rounded-lg border border-sky-200 bg-sky-50 p-3 text-sm leading-7 text-sky-900">
        هنگام قطع انترنت، کار عادی ادامه می‌یابد و همه تغییرات در همین کمپیوتر نگهداری می‌شوند. اطلاعات ارسال‌نشده هرگز حذف نمی‌شود.
        وقتی انترنت وصل است، هر تغییر در چند ثانیه به پایگاه داده آنلاین ارسال می‌شود و کمپیوترهای دیگر فروشگاه آن را فوراً دریافت می‌کنند.
        در حالت آفلاین به‌روزرسانی لحظه‌ای وجود ندارد: کمپیوترهای دیگر تغییرات این کمپیوتر را پس از وصل شدن دوباره انترنت می‌بینند.
        علاوه بر این، همگام‌سازی خودکار هر یک دقیقه انجام می‌شود.
      </div>
      <ConfirmDialog open={recoverAsk} title="ارسال دوباره اطلاعات به سرور"
        message="پایگاه داده سرور از یک نسخه پشتیبان قدیمی‌تر بازگردانی شده است. اطلاعاتی که در این کمپیوتر هست و در سرور نیست دوباره ارسال می‌شود. هیچ اطلاعاتی از این کمپیوتر حذف نمی‌شود. این کار را در هر کمپیوتر فروشگاه یک بار انجام دهید."
        confirmLabel="ارسال دوباره" onConfirm={recover} onClose={() => setRecoverAsk(false)} />
      {s && (!s.device.registered || s.last_error_code === "DEVICE_UNAUTHORIZED") && can("settings.manage") && <div className="mt-4"><RegisterDevice server={s.server} onDone={reloadAll} /></div>}
      {manage && (
        <div className="mt-6">
          <Tabs value={tab} onChange={setTab} tabs={[
            { value: "conflicts", label: "تعارض‌ها", count: open.length },
            { value: "queue", label: "صف ارسال", count: queue.data?.length },
          ]} />
          <div className="mt-4 space-y-4">
            {tab === "conflicts" && <>
              <ErrorBox message={conflicts.error} />
              {open.length === 0 && <p className="rounded-lg bg-white p-6 text-center text-sm text-slate-500">تعارض حل‌نشده‌ای وجود ندارد.</p>}
              {open.map((c) => <ConflictCard key={c.id} c={c} onResolved={reloadAll} />)}
              {resolved.length > 0 && <details className="rounded-lg bg-white p-3">
                <summary className="cursor-pointer text-sm text-slate-600">سابقه تعارض‌های حل‌شده ({formatNumber(resolved.length)})</summary>
                <div className="mt-3 space-y-3">{resolved.map((c) => <ConflictCard key={c.id} c={c} onResolved={reloadAll} />)}</div>
              </details>}
            </>}
            {tab === "queue" && (
              <DataTable loading={queue.loading} rows={queue.data} rowKey={(r) => r.group_id + r.entity_id} empty="همه تغییرات ارسال شده‌اند" columns={[
                { key: "created_at", header: "زمان", render: (r) => formatDateTime(r.created_at) },
                { key: "entity", header: "نوع", render: (r) => ENTITY_LABELS[r.entity] ?? r.entity },
                { key: "entity_id", header: "شناسه", render: (r) => <span className="ltr font-mono text-xs">{r.entity_id.slice(0, 13)}</span> },
                { key: "changes", header: "تعداد تغییر", align: "end", render: (r) => formatNumber(r.changes) },
              ]} />
            )}
          </div>
        </div>
      )}
    </div>
  );
}
