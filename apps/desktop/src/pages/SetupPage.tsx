import { useEffect, useMemo, useState } from "react";
import { Building2, Cloud, CloudOff, MapPin, RefreshCw, Store, Wifi } from "lucide-react";
import { ApiError, errorMessage, rpc } from "../lib/api";
import { Button, Card, ErrorBox, Field, Input, Spinner, cx } from "../components/ui";
import { SearchInput } from "../components/inputs";
import { ServerSettings, serverParams, type ServerInfo, type ServerParams } from "../components/ServerSettings";

type Mode = "choose" | "new" | "join";

interface Shop {
  id: string;
  name: string;
  city: string | null;
}

/** Friendly text for errors while talking to the online database. */
function onlineError(e: unknown): string {
  if (e instanceof ApiError && e.code === "NETWORK") {
    return "اتصال به پایگاه داده آنلاین برقرار نشد. انترنت این کمپیوتر را بررسی کنید و دوباره تلاش کنید.";
  }
  return errorMessage(e);
}

/** First run: create a new shop on this computer or join an existing one from the online database. */
export default function SetupPage({ server, onDone }: { server?: ServerInfo; onDone: () => void }) {
  const [mode, setMode] = useState<Mode>("choose");
  return (
    <div className="min-h-full bg-gradient-to-b from-slate-100 to-slate-200 px-6 py-12">
      <div className="mx-auto max-w-3xl">
        <div className="mb-8 flex items-center gap-3">
          <img src="/nano-logo.svg" alt="" className="size-12" />
          <div>
            <h1 className="text-2xl font-bold text-ink">راه‌اندازی NANO</h1>
            <p className="text-sm text-slate-500">این مرحله فقط یک بار روی هر کمپیوتر انجام می‌شود.</p>
          </div>
        </div>
        {mode === "choose" && (
          <div className="grid gap-4 md:grid-cols-2">
            {[
              { m: "join" as Mode, icon: Cloud, title: "فروشگاه موجود", text: "فروشگاه از قبل در پایگاه داده آنلاین ثبت شده است. فروشگاه را از فهرست انتخاب کنید؛ همه اطلاعات آن به این کمپیوتر دریافت می‌شود." },
              { m: "new" as Mode, icon: Store, title: "فروشگاه جدید", text: "اولین کمپیوتر یک فروشگاه تازه. حساب مدیر ساخته می‌شود و فروشگاه در پایگاه داده آنلاین ثبت می‌شود (یا بعداً)." },
            ].map((o) => (
              <button key={o.m} onClick={() => setMode(o.m)} className={cx("rounded-2xl border-2 border-transparent bg-white p-6 text-start shadow-sm transition hover:border-brand-500 hover:shadow-md")}>
                <o.icon className="mb-4 size-10 text-brand-600" />
                <div className="text-lg font-bold text-ink">{o.title}</div>
                <p className="mt-2 text-sm leading-7 text-slate-500">{o.text}</p>
              </button>
            ))}
          </div>
        )}
        {mode === "join" && <JoinShop server={server} onDone={onDone} onBack={() => setMode("choose")} />}
        {mode === "new" && <NewShop server={server} onDone={onDone} onBack={() => setMode("choose")} />}
        <p className="mt-6 text-center text-xs leading-6 text-slate-500">
          برنامه همیشه با پایگاه داده همین کمپیوتر کار می‌کند؛ وقتی انترنت وصل است، تغییرات در چند ثانیه با کمپیوترهای دیگر فروشگاه همگام می‌شود.
        </p>
      </div>
    </div>
  );
}

function JoinShop({ server, onDone, onBack }: { server?: ServerInfo; onDone: () => void; onBack: () => void }) {
  const [srv, setSrv] = useState<ServerParams>({});
  const [shops, setShops] = useState<Shop[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [q, setQ] = useState("");
  const [shop, setShop] = useState<Shop | null>(null);
  const [f, setF] = useState({ device_name: "", admin_username: "admin", admin_password: "" });
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = async () => {
    setLoading(true);
    setLoadError(null);
    try {
      setShops(await rpc<Shop[]>("setup.list_shops", { ...serverParams(srv) }));
    } catch (e) {
      setShops(null);
      setLoadError(e instanceof ApiError && e.code === "SERVER_NOT_CONFIGURED"
        ? "آدرس و کلید پایگاه داده آنلاین را وارد کنید و «دریافت فهرست» را بزنید."
        : onlineError(e));
    } finally {
      setLoading(false);
    }
  };
  useEffect(() => {
    if (server?.configured) load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const filtered = useMemo(() => {
    const t = q.trim().toLowerCase();
    return (shops ?? []).filter((s) => !t || s.name.toLowerCase().includes(t) || (s.city ?? "").toLowerCase().includes(t));
  }, [shops, q]);

  const join = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!shop) return;
    setBusy(true);
    setError(null);
    try {
      await rpc("setup.join_store", { ...serverParams(srv), shop_id: shop.id, ...f });
      onDone();
    } catch (err) {
      setError(err instanceof ApiError && err.code === "DEVICE_UNAUTHORIZED" ? "نام کاربری یا رمز عبور مدیر این فروشگاه نادرست است." : onlineError(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <ServerSettings server={server} value={srv} onChange={setSrv} />
      {!shop ? (
        <Card title="انتخاب فروشگاه" actions={<Button icon={<RefreshCw className="size-4" />} onClick={load} loading={loading}>دریافت فهرست</Button>}>
          {loadError && (
            <div className="mb-4 flex items-start gap-3 rounded-lg bg-amber-50 p-3 text-sm leading-7 text-amber-900">
              <CloudOff className="mt-1 size-5 shrink-0" />
              <div>{loadError}</div>
            </div>
          )}
          {loading && !shops && <Spinner label="در حال دریافت فهرست فروشگاه‌ها..." />}
          {!loading && !shops && !loadError && <p className="rounded-lg bg-slate-50 p-6 text-center text-sm text-slate-500">آدرس و کلید پایگاه داده آنلاین را وارد کنید و «دریافت فهرست» را بزنید.</p>}
          {shops && (
            <>
              <div className="mb-3"><SearchInput value={q} onChange={setQ} placeholder="جستجوی نام فروشگاه یا شهر..." autoFocus /></div>
              {filtered.length === 0 ? (
                <p className="rounded-lg bg-slate-50 p-6 text-center text-sm text-slate-500">
                  {shops.length === 0 ? "هنوز هیچ فروشگاهی در پایگاه داده آنلاین ثبت نشده است. «فروشگاه جدید» را انتخاب کنید." : "فروشگاهی با این نام پیدا نشد."}
                </p>
              ) : (
                <ul className="max-h-80 divide-y divide-slate-100 overflow-y-auto rounded-lg border border-slate-200">
                  {filtered.map((s) => (
                    <li key={s.id}>
                      <button type="button" onClick={() => setShop(s)} className="flex w-full items-center gap-3 px-4 py-3 text-start hover:bg-brand-50">
                        <Building2 className="size-5 text-brand-600" />
                        <span className="font-medium text-ink">{s.name}</span>
                        {s.city && <span className="flex items-center gap-1 text-xs text-slate-500"><MapPin className="size-3" />{s.city}</span>}
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </>
          )}
          <div className="mt-4"><Button onClick={onBack}>بازگشت</Button></div>
        </Card>
      ) : (
        <form onSubmit={join}>
          <Card title={<span className="flex items-center gap-2"><Building2 className="size-5 text-brand-600" />{shop.name}{shop.city && <span className="text-sm font-normal text-slate-500">— {shop.city}</span>}</span>}>
            <div className="space-y-5">
              <ErrorBox message={error} />
              <Field label="نام این کمپیوتر" hint="مثلاً «میز فروش ۲» یا «دفتر مدیر»">
                <Input value={f.device_name} onChange={(e) => setF({ ...f, device_name: e.target.value })} autoFocus />
              </Field>
              <div className="rounded-xl bg-slate-50 p-4">
                <div className="mb-3 text-sm font-semibold text-slate-700">حساب مدیر همین فروشگاه</div>
                <div className="grid gap-4 md:grid-cols-2">
                  <Field label="نام کاربری" required><Input value={f.admin_username} onChange={(e) => setF({ ...f, admin_username: e.target.value })} className="ltr text-left" autoComplete="off" /></Field>
                  <Field label="رمز عبور" required hint="فقط برای همین درخواست فرستاده می‌شود و ذخیره نمی‌شود.">
                    <Input type="password" value={f.admin_password} onChange={(e) => setF({ ...f, admin_password: e.target.value })} className="ltr text-left" autoComplete="off" />
                  </Field>
                </div>
              </div>
              {busy && <p className="flex items-center gap-2 text-sm text-slate-600"><Wifi className="size-4" />همه اطلاعات فروشگاه در حال دریافت است؛ بسته به حجم اطلاعات ممکن است چند دقیقه طول بکشد.</p>}
              <div className="flex gap-2">
                <Button type="submit" variant="primary" loading={busy}>اتصال و دریافت همه اطلاعات</Button>
                <Button onClick={() => { setShop(null); setError(null); }} disabled={busy}>فروشگاه دیگر</Button>
              </div>
            </div>
          </Card>
        </form>
      )}
    </div>
  );
}

function NewShop({ server, onDone, onBack }: { server?: ServerInfo; onDone: () => void; onBack: () => void }) {
  const [srv, setSrv] = useState<ServerParams>({});
  const [online, setOnline] = useState(true);
  const [f, setF] = useState({
    store_name: "NANO", store_phone: "", store_address: "", city: "", device_name: "",
    admin_username: "admin", admin_full_name: "", admin_password: "", confirm: "", signup_code: "",
  });
  const set = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.value });
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [offlineNote, setOfflineNote] = useState<string | null>(null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (f.admin_password !== f.confirm) return setError("تکرار رمز عبور مطابقت ندارد");
    if (online && !f.signup_code.trim()) return setError("کد ثبت فروشگاه را وارد کنید یا گزینه ثبت آنلاین را بردارید");
    setBusy(true);
    try {
      const r = await rpc<{ ok: boolean; online?: boolean; online_error?: string; online_error_code?: string }>("setup.create_store", {
        store_name: f.store_name, store_phone: f.store_phone, store_address: f.store_address, device_name: f.device_name,
        admin_username: f.admin_username, admin_full_name: f.admin_full_name, admin_password: f.admin_password,
        online: online ? { signup_code: f.signup_code, city: f.city, ...serverParams(srv) } : undefined,
      });
      if (online && r.online === false) {
        setOfflineNote(r.online_error_code === "NETWORK"
          ? "فروشگاه در این کمپیوتر ساخته شد ولی اتصال به پایگاه داده آنلاین برقرار نشد. بعداً از صفحه «همگام‌سازی» فروشگاه را ثبت کنید."
          : `فروشگاه در این کمپیوتر ساخته شد ولی ثبت آنلاین انجام نشد: ${r.online_error ?? ""} — بعداً از صفحه «همگام‌سازی» دوباره تلاش کنید.`);
      } else {
        onDone();
      }
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  if (offlineNote) {
    return (
      <Card title="فروشگاه ساخته شد">
        <div className="mb-4 flex items-start gap-3 rounded-lg bg-amber-50 p-3 text-sm leading-7 text-amber-900"><CloudOff className="mt-1 size-5 shrink-0" />{offlineNote}</div>
        <Button variant="primary" onClick={onDone}>ادامه</Button>
      </Card>
    );
  }

  return (
    <form onSubmit={submit}>
      <Card title="فروشگاه جدید">
        <div className="space-y-5">
          <ErrorBox message={error} />
          <div className="grid gap-4 md:grid-cols-2">
            <Field label="نام فروشگاه" required><Input value={f.store_name} onChange={set("store_name")} /></Field>
            <Field label="شهر"><Input value={f.city} onChange={set("city")} /></Field>
            <Field label="شماره تماس فروشگاه"><Input value={f.store_phone} onChange={set("store_phone")} className="ltr text-left" /></Field>
            <Field label="آدرس فروشگاه"><Input value={f.store_address} onChange={set("store_address")} /></Field>
          </div>
          <Field label="نام این کمپیوتر" hint="مثلاً «میز فروش ۱» یا «دفتر مدیر»">
            <Input value={f.device_name} onChange={set("device_name")} />
          </Field>
          <div className="rounded-xl bg-slate-50 p-4">
            <div className="mb-3 flex items-center gap-2 text-sm font-semibold text-slate-700"><Building2 className="size-4" /> حساب مدیر</div>
            <div className="grid gap-4 md:grid-cols-2">
              <Field label="نام کامل مدیر" required><Input value={f.admin_full_name} onChange={set("admin_full_name")} /></Field>
              <Field label="نام کاربری" required><Input value={f.admin_username} onChange={set("admin_username")} className="ltr text-left" /></Field>
              <Field label="رمز عبور" required hint="حداقل ۸ حرف، شامل حروف و اعداد">
                <Input type="password" value={f.admin_password} onChange={set("admin_password")} className="ltr text-left" />
              </Field>
              <Field label="تکرار رمز عبور" required><Input type="password" value={f.confirm} onChange={set("confirm")} className="ltr text-left" /></Field>
            </div>
          </div>
          <div className="rounded-xl border border-slate-200 p-4">
            <label className="flex items-center gap-2 text-sm font-semibold text-slate-700">
              <input type="checkbox" checked={online} onChange={(e) => setOnline(e.target.checked)} className="size-4" />
              <Cloud className="size-4 text-brand-600" />
              همین حالا در پایگاه داده آنلاین ثبت شود
            </label>
            {online && (
              <div className="mt-4 space-y-4">
                <Field label="کد ثبت فروشگاه" required hint="این کد را از مسئول فنی بگیرید.">
                  <Input type="password" value={f.signup_code} onChange={set("signup_code")} className="ltr text-left" autoComplete="off" />
                </Field>
                <ServerSettings server={server} value={srv} onChange={setSrv} />
              </div>
            )}
            {!online && <p className="mt-2 text-xs leading-6 text-slate-500">فروشگاه فقط در همین کمپیوتر ساخته می‌شود. بعداً از صفحه «همگام‌سازی» می‌توانید آن را آنلاین کنید؛ هیچ اطلاعاتی از دست نمی‌رود.</p>}
          </div>
          <div className="flex gap-2">
            <Button type="submit" variant="primary" loading={busy}>ایجاد فروشگاه</Button>
            <Button onClick={onBack} disabled={busy}>بازگشت</Button>
          </div>
        </div>
      </Card>
    </form>
  );
}
