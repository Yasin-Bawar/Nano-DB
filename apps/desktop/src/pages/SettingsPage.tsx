import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { Archive, CreditCard, Download, FolderOpen, KeyRound, RotateCcw, Save, ShieldCheck } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { ApiError, isTauri, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { updateErrorMessage } from "../lib/updater";
import { formatBytes, formatDateTime, formatNumber } from "../lib/format";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog, Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, ErrorBox, Field, Input, InfoRow, PageHeader, Tabs, Textarea } from "../components/ui";
import { ChangePasswordModal } from "./ChangePasswordModal";

type Tab = "store" | "security" | "backup" | "reader" | "updates";

function StoreSettings() {
  const toast = useToast();
  const { can } = useAuth();
  const { data, loading, error } = useRpc<Record<string, string>>("settings.get");
  const [v, setV] = useState<Record<string, string>>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { if (data) setV(data); }, [data]);
  const editable = can("settings.manage");
  const set = (k: string, val: string) => setV((s) => ({ ...s, [k]: val }));
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const keys = ["store_name", "store_phone", "store_address", "warranty_terms_motorcycle",
        "warranty_terms_battery", "free_service_terms", "free_service_months", "free_service_visits", "currency_label",
        // The warehouse half: printed on the sheet the shop's worker signs
        // when goods leave the store house.
        "dispatch_note_footer"];
      const values = Object.fromEntries(keys.map((k) => [k, v[k] ?? ""]));
      setV(await rpc("settings.save", { values }));
      toast.success("تنظیمات ذخیره شد و به کمپیوترهای دیگر ارسال می‌شود");
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  if (loading && !data) return null;
  return (
    <Card title="مشخصات فروشگاه، گدام و چاپ">
      <ErrorBox message={error ?? (err && !err.field ? err.message : null)} />
      <div className="grid max-w-4xl gap-4 md:grid-cols-2">
        <Field label="نام فروشگاه" required error={err?.field === "store_name" ? err.message : null}><Input value={v.store_name ?? ""} onChange={(e) => set("store_name", e.target.value)} disabled={!editable} /></Field>
        <Field label="شماره تماس"><Input value={v.store_phone ?? ""} onChange={(e) => set("store_phone", e.target.value)} className="ltr text-left" disabled={!editable} /></Field>
        <Field label="آدرس" className="md:col-span-2"><Input value={v.store_address ?? ""} onChange={(e) => set("store_address", e.target.value)} disabled={!editable} /></Field>
        <Field label="واحد پول" hint="روی چاپ‌ها نشان داده می‌شود"><Input value={v.currency_label ?? ""} onChange={(e) => set("currency_label", e.target.value)} disabled={!editable} /></Field>
        <Field label="مدت آچارکشی رایگان (ماه)" hint="پیش‌فرض فاکتور جدید"><Input value={v.free_service_months ?? ""} onChange={(e) => set("free_service_months", e.target.value)} className="ltr text-left" disabled={!editable} /></Field>
        <Field label="تعداد مراجعه رایگان" hint="پیش‌فرض فاکتور جدید"><Input value={v.free_service_visits ?? ""} onChange={(e) => set("free_service_visits", e.target.value)} className="ltr text-left" disabled={!editable} /></Field>
        <Field label="شرایط گرانتی موترسایکل" hint="برای سابقه فروشگاه نگهداری می‌شود" className="md:col-span-2"><Textarea value={v.warranty_terms_motorcycle ?? ""} onChange={(e) => set("warranty_terms_motorcycle", e.target.value)} disabled={!editable} /></Field>
        <Field label="شرایط گرانتی باتری" hint="روی کارت گرانتی چاپ می‌شود" className="md:col-span-2"><Textarea value={v.warranty_terms_battery ?? ""} onChange={(e) => set("warranty_terms_battery", e.target.value)} disabled={!editable} /></Field>
        <Field label="شرایط آچارکشی رایگان" hint="روی فاکتور چاپ می‌شود" className="md:col-span-2"><Textarea value={v.free_service_terms ?? ""} onChange={(e) => set("free_service_terms", e.target.value)} disabled={!editable} /></Field>
        <Field label="متن پایین برگه تحویل" hint="روی برگه‌ای که کارگر فروشگاه هنگام تحویل جنس امضا می‌کند چاپ می‌شود" className="md:col-span-2"><Textarea value={v.dispatch_note_footer ?? ""} onChange={(e) => set("dispatch_note_footer", e.target.value)} disabled={!editable} /></Field>
      </div>
      {editable && <Button className="mt-4" variant="primary" icon={<Save className="size-4" />} loading={busy} onClick={save}>ذخیره</Button>}
    </Card>
  );
}

/**
 * Which card reader this computer uses.
 *
 * Only readers that speak PC/SC appear here. One that pretends to be a
 * keyboard never will, and does not need to: it types the card's number into
 * whatever field has the cursor, with nothing to choose and nothing to set.
 * An empty list therefore means one of two quite different things, and the
 * words below have to cover both without sending a shopkeeper to look for a
 * fault that may not exist.
 */
function ReaderSettings() {
  const toast = useToast();
  const [readers, setReaders] = useState<string[] | null>(null);
  const [chosen, setChosen] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [testing, setTesting] = useState(false);

  const refresh = async () => {
    setErr(null);
    try {
      // The chosen reader comes back with the list, because it is kept on
      // this computer's own row rather than among the shop's settings.
      const out = await rpc<{ readers: string[]; chosen: string }>("nfc.readers");
      setReaders(out.readers);
      setChosen(out.chosen ?? "");
    } catch (e: any) {
      setErr(e.message);
      setReaders([]);
    }
  };
  useEffect(() => { void refresh(); }, []);

  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      await rpc("nfc.choose", { reader: chosen });
      toast.success("کارت‌خوان ذخیره شد");
    } catch (e: any) {
      setErr(e.message);
    } finally {
      setBusy(false);
    }
  };

  // Reading a card is the only honest test. A reader can be listed, chosen and
  // saved and still be the wrong one, or face down, or have no card on it.
  const test = async () => {
    setTesting(true);
    setErr(null);
    try {
      const out = await rpc<{ uid: string | null }>("nfc.read");
      if (out.uid) toast.success(`کارت خوانده شد: ${out.uid}`);
      else toast.info("کارتی روی کارت‌خوان نیست. کارت را بگذارید و دوباره امتحان کنید.");
    } catch (e: any) {
      setErr(e.message);
    } finally {
      setTesting(false);
    }
  };

  return (
    <Card title={<span className="flex items-center gap-2"><CreditCard className="size-5 text-brand-600" />کارت‌خوان NFC</span>}>
      <p className="mb-4 text-sm leading-7 text-slate-600">
        بعضی کارت‌خوان‌ها خودشان شماره کارت را مثل کیبورد تایپ می‌کنند؛ آن‌ها در این فهرست نمی‌آیند و به تنظیم هم ضرورت ندارند.
        اگر کارت‌خوان شما تایپ نمی‌کند، باید از این فهرست انتخاب شود.
      </p>
      <ErrorBox message={err} />
      {readers === null ? (
        <p className="text-sm text-slate-500">در حال جستجوی کارت‌خوان‌ها…</p>
      ) : readers.length === 0 ? (
        <p className="rounded-lg bg-amber-50 px-3 py-2 text-sm leading-7 text-amber-800">
          هیچ کارت‌خوانی پیدا نشد. اگر کارت‌خوان وصل است و در نوت‌پد شماره را تایپ می‌کند، همه‌چیز درست است و اینجا کاری ندارید.
          در غیر آن، کارت‌خوان را به سوکت دیگر وصل کنید و «جستجوی دوباره» را بزنید.
        </p>
      ) : (
        <Field
          label="کارت‌خوان این کمپیوتر"
          hint="این انتخاب فقط برای همین کمپیوتر است و به کمپیوترهای دیگر دکان نمی‌رود. اگر یک کارت‌خوان بیشتر ندارید، همین یکی خودکار استفاده می‌شود."
        >
          <select
            value={chosen}
            onChange={(e) => setChosen(e.target.value)}
            className="w-full rounded-lg border border-slate-300 bg-white px-3 py-2 text-sm"
          >
            <option value="">— خودکار —</option>
            {readers.map((r) => <option key={r} value={r}>{r}</option>)}
          </select>
        </Field>
      )}
      <div className="mt-4 flex flex-wrap gap-2">
        <Button variant="secondary" icon={<RotateCcw className="size-4" />} onClick={refresh}>جستجوی دوباره</Button>
        {readers !== null && readers.length > 0 && (
          <>
            <Button variant="primary" icon={<Save className="size-4" />} loading={busy} onClick={save}>ذخیره</Button>
            <Button variant="secondary" loading={testing} onClick={test}>آزمایش خواندن کارت</Button>
          </>
        )}
      </div>
    </Card>
  );
}

function SecuritySettings() {
  const toast = useToast();
  const { can } = useAuth();
  const { data } = useRpc<Record<string, string>>("settings.get");
  const [timeout, setTimeoutV] = useState("15");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pw, setPw] = useState(false);
  useEffect(() => { if (data) setTimeoutV(data.session_timeout_minutes); }, [data]);
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      await rpc("settings.save", { values: { session_timeout_minutes: String(Number(timeout) || 0) } });
      toast.success("زمان خروج خودکار ذخیره شد");
    } catch (e: any) {
      setErr(e.message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="grid gap-4 lg:grid-cols-2">
      <Card title="حساب من">
        <p className="mb-3 text-sm text-slate-600">رمز عبور خود را به صورت منظم تغییر دهید و آن را با دیگران شریک نسازید.</p>
        <Button icon={<KeyRound className="size-4" />} onClick={() => setPw(true)}>تغییر رمز عبور</Button>
      </Card>
      {can("settings.manage") && (
        <Card title="خروج خودکار">
          <ErrorBox message={err} />
          <Field label="خروج پس از چند دقیقه بیکاری" hint="بین ۱ تا ۴۸۰ دقیقه. حداکثر طول هر جلسه ۱۲ ساعت است.">
            <Input type="number" min={1} max={480} value={timeout} onChange={(e) => setTimeoutV(e.target.value)} className="w-32" />
          </Field>
          <Button className="mt-3" variant="primary" loading={busy} onClick={save}>ذخیره</Button>
        </Card>
      )}
      <Card title="حفاظت از اطلاعات" className="lg:col-span-2">
        <ul className="list-disc space-y-2 ps-5 text-sm leading-7 text-slate-600">
          <li>دیتابیس این کمپیوتر با کلید AES-256 (SQLCipher) رمزگذاری شده است. کلید در Windows Credential Manager نگهداری می‌شود، نه در فایل.</li>
          <li>رمزهای عبور کارمندان با Argon2id هش می‌شوند و هیچ رمزی به صورت متن ساده ذخیره نمی‌شود.</li>
          <li>کلید اتصال این کمپیوتر به سرور نیز در Credential Manager است؛ رمز مدیر سرور ذخیره نمی‌شود.</li>
          <li>پنج بار ورود ناموفق، حساب را برای ۵ دقیقه قفل می‌کند. همه رویدادهای مهم در <Link to="/audit" className="text-brand-700 hover:underline">گزارش رویدادها</Link> ثبت می‌شوند.</li>
        </ul>
      </Card>
      <ChangePasswordModal open={pw} onClose={() => setPw(false)} />
    </div>
  );
}

function BackupPassword({ open, title, confirm, onClose, onSubmit, hint }: { open: boolean; title: string; confirm: boolean; hint?: string; onClose: () => void; onSubmit: (pw: string) => Promise<void> }) {
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setPw(""); setPw2(""); setErr(null); }, [open]);
  const submit = async () => {
    if (confirm && pw !== pw2) return setErr("رمزها یکسان نیستند");
    setBusy(true);
    setErr(null);
    try { await onSubmit(pw); } catch (e: any) { setErr(e.message); } finally { setBusy(false); }
  };
  return (
    <Modal open={open} onClose={onClose} size="sm" title={title}
      footer={<><Button variant="primary" loading={busy} disabled={!pw} onClick={submit}>ادامه</Button><Button onClick={onClose}>انصراف</Button></>}>
      <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); submit(); }}>
        <ErrorBox message={err} />
        {hint && <p className="text-sm leading-7 text-slate-600">{hint}</p>}
        <Field label="رمز فایل پشتیبان"><Input type="password" value={pw} onChange={(e) => setPw(e.target.value)} className="ltr text-left" autoFocus autoComplete="off" /></Field>
        {confirm && <Field label="تکرار رمز"><Input type="password" value={pw2} onChange={(e) => setPw2(e.target.value)} className="ltr text-left" autoComplete="off" /></Field>}
      </form>
    </Modal>
  );
}

function BackupSettings({ onRestored }: { onRestored: () => void }) {
  const toast = useToast();
  const { logout } = useAuth();
  const info = useRpc<any>("backup.info");
  const list = useRpc<any[]>("backup.list");
  const [createPath, setCreatePath] = useState<string | null>(null);
  const [restore, setRestore] = useState<{ path: string; automatic: boolean; password?: string } | null>(null);
  const [askPassword, setAskPassword] = useState<{ path: string } | null>(null);
  const [unsynced, setUnsynced] = useState<string | null>(null);

  const pickSave = async () => {
    if (!isTauri()) return toast.error("این گزینه فقط در نسخه دسکتاپ کار می‌کند");
    const { save } = await import("@tauri-apps/plugin-dialog");
    const stamp = new Date().toISOString().slice(0, 16).replace(/[:T]/g, "-");
    const path = await save({ title: "ذخیره نسخه پشتیبان", defaultPath: `NANO-backup-${stamp}.nanobak`, filters: [{ name: "NANO Backup", extensions: ["nanobak"] }] });
    if (path) setCreatePath(path);
  };
  const pickOpen = async () => {
    if (!isTauri()) return toast.error("این گزینه فقط در نسخه دسکتاپ کار می‌کند");
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ title: "انتخاب فایل پشتیبان", multiple: false, directory: false, filters: [{ name: "NANO Backup", extensions: ["nanobak", "db"] }] });
    if (typeof path === "string") setAskPassword({ path });
  };
  const doRestore = async (r: { path: string; password?: string }, confirmUnsynced = false) => {
    try {
      await rpc("backup.restore", { path: r.path, password: r.password ?? null, confirm_unsynced: confirmUnsynced });
      toast.success("بازیابی انجام شد. لطفاً دوباره وارد شوید.");
      setRestore(null);
      setUnsynced(null);
      await logout().catch(() => {});
      onRestored();
    } catch (e: any) {
      if (e instanceof ApiError && e.code === "UNSYNCED_DATA") {
        setUnsynced(e.message);
        return;
      }
      throw e;
    }
  };

  return (
    <div className="space-y-4">
      <div className="grid gap-4 lg:grid-cols-2">
        <Card title={<span className="flex items-center gap-2"><Archive className="size-5 text-brand-600" />تهیه نسخه پشتیبان</span>}>
          <p className="mb-3 text-sm leading-7 text-slate-600">یک فایل رمزگذاری‌شده از همه اطلاعات این کمپیوتر بسازید و آن را روی فلش یا هارد دیگر نگهداری کنید. بدون رمز، فایل قابل باز شدن نیست.</p>
          <Button variant="primary" icon={<Download className="size-4" />} onClick={pickSave}>ساخت فایل پشتیبان...</Button>
        </Card>
        <Card title={<span className="flex items-center gap-2"><RotateCcw className="size-5 text-amber-600" />بازیابی</span>}>
          <p className="mb-3 text-sm leading-7 text-slate-600">بازیابی، اطلاعات فعلی این کمپیوتر را با نسخه پشتیبان جایگزین می‌کند. دیتابیس فعلی حذف نمی‌شود و در پوشه اطلاعات با نام <span className="ltr">nano.db.before-restore-…</span> نگهداری می‌شود.</p>
          <Button icon={<FolderOpen className="size-4" />} onClick={pickOpen}>انتخاب فایل پشتیبان...</Button>
        </Card>
      </div>
      {info.data && (
        <Card title="محل اطلاعات">
          <InfoRow label="پوشه اطلاعات"><span className="ltr text-xs">{info.data.data_dir}</span></InfoRow>
          <InfoRow label="پشتیبان خودکار"><span className="ltr text-xs">{info.data.backups_dir}</span></InfoRow>
          <InfoRow label="تغییرات ارسال‌نشده">{formatNumber(info.data.pending_sync_groups)}</InfoRow>
        </Card>
      )}
      <Card title="نسخه‌های پشتیبان موجود در این کمپیوتر" padded={false}>
        <p className="px-4 pt-3 text-xs text-slate-500">پشتیبان خودکار روزانه ساخته می‌شود و ۱۴ نسخه آخر نگهداری می‌گردد. پشتیبان خودکار با کلید همین کمپیوتر رمزگذاری شده و فقط در همین کمپیوتر قابل بازیابی است.</p>
        <DataTable loading={list.loading} rows={list.data} rowKey={(r) => r.path} empty="هنوز نسخه پشتیبانی ساخته نشده" columns={[
          { key: "name", header: "فایل", render: (r) => <span className="ltr text-xs">{r.name}</span> },
          { key: "automatic", header: "نوع", render: (r) => r.automatic ? <Badge tone="blue">خودکار</Badge> : <Badge>دستی</Badge> },
          { key: "modified", header: "زمان", render: (r) => formatDateTime(r.modified) },
          { key: "size", header: "اندازه", align: "end", render: (r) => formatBytes(r.size) },
          { key: "x", header: "", sortable: false, render: (r) => <Button size="sm" variant="ghost" onClick={() => (r.automatic ? setRestore({ path: r.path, automatic: true }) : setAskPassword({ path: r.path }))}>بازیابی</Button> },
        ]} />
      </Card>

      <BackupPassword open={!!createPath} confirm title="رمز فایل پشتیبان"
        hint="حداقل ۸ حرف. این رمز را در جای امن یادداشت کنید؛ بدون آن بازیابی ممکن نیست."
        onClose={() => setCreatePath(null)}
        onSubmit={async (password) => {
          const r = await rpc<any>("backup.create", { path: createPath, password });
          toast.success(`نسخه پشتیبان ساخته و بررسی شد (${formatBytes(r.size)})`);
          setCreatePath(null);
          list.reload();
        }} />
      <BackupPassword open={!!askPassword} confirm={false} title="رمز فایل پشتیبان"
        onClose={() => setAskPassword(null)}
        onSubmit={async (password) => { setRestore({ path: askPassword!.path, automatic: false, password }); setAskPassword(null); }} />
      <ConfirmDialog open={!!restore && !unsynced} danger title="بازیابی نسخه پشتیبان" confirmLabel="بازیابی"
        message={<>اطلاعات فعلی این کمپیوتر با فایل <span className="ltr text-xs">{restore?.path}</span> جایگزین می‌شود و همه کاربران باید دوباره وارد شوند. ادامه می‌دهید؟</>}
        onClose={() => setRestore(null)}
        onConfirm={async () => { try { await doRestore(restore!); } catch (e: any) { toast.error(e.message); setRestore(null); } }} />
      <ConfirmDialog open={!!unsynced} danger title="تغییرات ارسال‌نشده" confirmLabel="با این حال بازیابی شود"
        message={<>{unsynced}<br /><br />پیشنهاد: ابتدا به انترنت وصل شوید و همگام‌سازی کنید.</>}
        onClose={() => { setUnsynced(null); setRestore(null); }}
        onConfirm={async () => { try { await doRestore(restore!, true); } catch (e: any) { toast.error(e.message); setUnsynced(null); setRestore(null); } }} />
    </div>
  );
}

function UpdateSettings() {
  const toast = useToast();
  const { data: status } = useRpc<any>("app.status");
  const [state, setState] = useState<"idle" | "checking" | "none" | "available" | "downloading" | "ready">("idle");
  const [update, setUpdate] = useState<any>(null);
  const [progress, setProgress] = useState<{ got: number; total: number | null }>({ got: 0, total: null });
  const check = async () => {
    if (!isTauri()) return toast.error("این گزینه فقط در نسخه دسکتاپ کار می‌کند");
    setState("checking");
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      const u = await check();
      setUpdate(u);
      setState(u ? "available" : "none");
    } catch (e: any) {
      // A feed with no release yet is not a failure: it means nothing newer
      // exists, which is what "none" already tells the person.
      const message = updateErrorMessage(e);
      setState(message ? "idle" : "none");
      if (message) toast.error(message);
    }
  };
  const install = async () => {
    setState("downloading");
    try {
      let got = 0;
      await update.downloadAndInstall((ev: any) => {
        if (ev.event === "Started") setProgress({ got: 0, total: ev.data.contentLength ?? null });
        if (ev.event === "Progress") { got += ev.data.chunkLength; setProgress((p) => ({ ...p, got })); }
      });
      setState("ready");
    } catch (e: any) {
      setState("available");
      toast.error(`نصب به‌روزرسانی ناموفق بود: ${e?.message ?? e}`);
    }
  };
  const restart = async () => {
    const { relaunch } = await import("@tauri-apps/plugin-process");
    await relaunch();
  };
  return (
    <Card title="به‌روزرسانی برنامه">
      <InfoRow label="نسخه فعلی"><span className="ltr">{status?.version}</span></InfoRow>
      <InfoRow label="نسخه دیتابیس"><span className="ltr">{status?.schema_version}</span></InfoRow>
      <div className="mt-4 space-y-3 text-sm">
        {state === "none" && <p className="flex items-center gap-2 text-emerald-700"><ShieldCheck className="size-4" />شما آخرین نسخه را دارید.</p>}
        {state === "available" && update && (
          <div className="rounded-lg border border-brand-200 bg-brand-50 p-3">
            <div className="font-semibold">نسخه <span className="ltr">{update.version}</span> آماده نصب است.</div>
            {update.body && <pre className="mt-2 whitespace-pre-wrap font-[inherit] text-slate-600">{update.body}</pre>}
            <p className="mt-2 text-xs text-slate-500">فایل به‌روزرسانی با امضای دیجیتال NANO بررسی می‌شود. اطلاعات شما حفظ می‌شود.</p>
          </div>
        )}
        {state === "downloading" && <p>در حال دانلود... {progress.total ? `${Math.round((progress.got / progress.total) * 100)}٪` : formatBytes(progress.got)}</p>}
        {state === "ready" && <p className="text-emerald-700">به‌روزرسانی نصب شد. برای تکمیل، برنامه را دوباره راه‌اندازی کنید.</p>}
        <div className="flex gap-2">
          {(state === "idle" || state === "none" || state === "checking") && <Button loading={state === "checking"} onClick={check}>بررسی به‌روزرسانی</Button>}
          {state === "available" && <Button variant="primary" onClick={install}>دانلود و نصب</Button>}
          {state === "ready" && <Button variant="primary" onClick={restart}>راه‌اندازی دوباره</Button>}
        </div>
        <p className="text-xs leading-6 text-slate-500">اگر انترنت در دسترس نیست، فایل نصب جدید (MSI) را از مسئول فنی بگیرید و اجرا کنید؛ نصب جدید روی نسخه قبلی انجام می‌شود و اطلاعات حذف نمی‌شود.</p>
      </div>
    </Card>
  );
}

export default function SettingsPage({ onStatusChange }: { onStatusChange: () => void }) {
  const { can } = useAuth();
  const tabs: { value: Tab; label: string }[] = [
    { value: "store", label: "فروشگاه" },
    { value: "security", label: "امنیت" },
    ...(can("backup.manage") ? [{ value: "backup" as Tab, label: "پشتیبان و بازیابی" }] : []),
    { value: "reader", label: "کارت‌خوان" },
    { value: "updates", label: "به‌روزرسانی" },
  ];
  const [tab, setTab] = useState<Tab>("store");
  return (
    <div>
      <PageHeader title="تنظیمات" subtitle={<>اتصال به سرور در صفحه <Link to="/sync" className="text-brand-700 hover:underline">همگام‌سازی</Link></>} />
      <div className="mb-4"><Tabs value={tab} onChange={setTab} tabs={tabs} /></div>
      {tab === "store" && <StoreSettings />}
      {tab === "security" && <SecuritySettings />}
      {tab === "backup" && <BackupSettings onRestored={onStatusChange} />}
      {tab === "reader" && <ReaderSettings />}
      {tab === "updates" && <UpdateSettings />}
    </div>
  );
}
