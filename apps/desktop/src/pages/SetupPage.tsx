import { useState } from "react";
import { Building2, Cloud, Store } from "lucide-react";
import { errorMessage, rpc } from "../lib/api";
import { Button, Card, ErrorBox, Field, Input, cx } from "../components/ui";

type Mode = "choose" | "new" | "join";

/** First run: create a new store on this computer or join an existing one. */
export default function SetupPage({ onDone }: { onDone: () => void }) {
  // Opens on the form rather than on a choice. Joining an existing shop is
  // what signing in does now, so the only thing left here is creating the one
  // shop in the first place -- which happens once, ever.
  const [mode, setMode] = useState<Mode>("new");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [f, setF] = useState({
    store_name: "NANO",
    store_phone: "",
    store_address: "",
    device_name: "",
    admin_username: "admin",
    admin_full_name: "",
    admin_password: "",
    confirm: "",
    server_url: "https://",
  });
  const set = (k: keyof typeof f) => (e: React.ChangeEvent<HTMLInputElement>) => setF({ ...f, [k]: e.target.value });

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (mode === "new" && f.admin_password !== f.confirm) return setError("تکرار رمز عبور مطابقت ندارد");
    setBusy(true);
    try {
      if (mode === "new") {
        await rpc("setup.create_store", {
          store_name: f.store_name, store_phone: f.store_phone, store_address: f.store_address, device_name: f.device_name,
          admin_username: f.admin_username, admin_full_name: f.admin_full_name, admin_password: f.admin_password,
        });
      } else {
        await rpc("setup.join_store", { server_url: f.server_url, device_name: f.device_name, admin_username: f.admin_username, admin_password: f.admin_password });
      }
      onDone();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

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
              { m: "new" as Mode, icon: Store, title: "فروشگاه جدید", text: "اولین کمپیوتر فروشگاه. حساب مدیر ساخته می‌شود و بعداً می‌توانید به سرور مرکزی وصل شوید." },
              { m: "join" as Mode, icon: Cloud, title: "اتصال به فروشگاه موجود", text: "کمپیوتر دوم یا بعدی. با حساب مدیر به سرور مرکزی وصل شوید تا همه اطلاعات دریافت شود." },
            ].map((o) => (
              <button key={o.m} onClick={() => setMode(o.m)} className={cx("rounded-2xl border-2 border-transparent bg-white p-6 text-start shadow-sm transition hover:border-brand-500 hover:shadow-md")}>
                <o.icon className="mb-4 size-10 text-brand-600" />
                <div className="text-lg font-bold text-ink">{o.title}</div>
                <p className="mt-2 text-sm leading-7 text-slate-500">{o.text}</p>
              </button>
            ))}
          </div>
        )}
        {mode !== "choose" && (
          <form onSubmit={submit}>
            <Card title={mode === "new" ? "فروشگاه جدید" : "اتصال به فروشگاه موجود"}>
              <div className="space-y-5">
                <ErrorBox message={error} />
                {mode === "new" && (
                  <div className="grid gap-4 md:grid-cols-2">
                    <Field label="نام فروشگاه" required><Input value={f.store_name} onChange={set("store_name")} /></Field>
                    <Field label="شماره تماس فروشگاه"><Input value={f.store_phone} onChange={set("store_phone")} className="ltr text-left" /></Field>
                    <Field label="آدرس فروشگاه" className="md:col-span-2"><Input value={f.store_address} onChange={set("store_address")} /></Field>
                  </div>
                )}
                {mode === "join" && (
                  <Field label="آدرس سرور مرکزی" required hint="مثال: https://nano.example.com">
                    <Input value={f.server_url} onChange={set("server_url")} className="ltr text-left" />
                  </Field>
                )}
                <Field label="نام این کمپیوتر" hint="مثلاً «میز فروش ۱» یا «دفتر مدیر»">
                  <Input value={f.device_name} onChange={set("device_name")} />
                </Field>
                <div className="rounded-xl bg-slate-50 p-4">
                  <div className="mb-3 flex items-center gap-2 text-sm font-semibold text-slate-700"><Building2 className="size-4" /> حساب مدیر</div>
                  <div className="grid gap-4 md:grid-cols-2">
                    {mode === "new" && <Field label="نام کامل مدیر" required><Input value={f.admin_full_name} onChange={set("admin_full_name")} /></Field>}
                    <Field label="نام کاربری" required><Input value={f.admin_username} onChange={set("admin_username")} className="ltr text-left" /></Field>
                    <Field label="رمز عبور" required hint={mode === "new" ? "حداقل ۸ حرف، شامل حروف و اعداد" : undefined}>
                      <Input type="password" value={f.admin_password} onChange={set("admin_password")} className="ltr text-left" />
                    </Field>
                    {mode === "new" && <Field label="تکرار رمز عبور" required><Input type="password" value={f.confirm} onChange={set("confirm")} className="ltr text-left" /></Field>}
                  </div>
                </div>
                <div className="flex gap-2">
                  <Button type="submit" variant="primary" loading={busy}>{mode === "new" ? "ایجاد فروشگاه" : "اتصال و دریافت اطلاعات"}</Button>
                  <Button onClick={() => setMode("choose")}>بازگشت</Button>
                </div>
              </div>
            </Card>
          </form>
        )}
      </div>
    </div>
  );
}
