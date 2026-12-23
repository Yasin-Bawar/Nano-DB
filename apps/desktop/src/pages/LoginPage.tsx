import { useState } from "react";
import { Lock, LogIn } from "lucide-react";
import type { AppStatus } from "../App";
import { useAuth } from "../context/AuthContext";
import { errorMessage } from "../lib/api";
import { Button, ErrorBox, Field, Input } from "../components/ui";

export default function LoginPage({ status }: { status: AppStatus }) {
  const { login, locked } = useAuth();
  const [username, setUsername] = useState(locked?.username ?? "");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await login(username, password);
    } catch (err) {
      setError(errorMessage(err));
      setPassword("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full">
      <div className="hidden w-[46%] flex-col justify-between bg-gradient-to-br from-ink via-slate-900 to-brand-900 p-12 text-white lg:flex">
        <div className="flex items-center gap-3">
          <img src="/nano-logo.svg" alt="" className="size-12" />
          <span className="text-2xl font-extrabold tracking-widest ltr">NANO</span>
        </div>
        <div>
          <h1 className="text-4xl font-bold leading-[1.6]">سیستم مدیریت فروش، گدام و خدمات سیکل‌های برقی</h1>
          <p className="mt-4 max-w-md leading-8 text-slate-300">
            فاکتور، گرانتی و آچارکشی، ترمیم، کتلاگ پرزه، گدام و حساب — همه در یک برنامه، حتی بدون انترنت. اطلاعات بعد از اتصال با سرور مرکزی همگام می‌شود.
          </p>
        </div>
        <div className="text-sm text-slate-400">
          {status.store_name} · دستگاه <span className="ltr">{status.device.code}</span> · نسخه <span className="ltr">{status.version}</span>
        </div>
      </div>
      <div className="flex flex-1 items-center justify-center bg-white p-8">
        <form onSubmit={submit} className="w-full max-w-sm space-y-5">
          <div>
            {locked ? (
              <div className="mb-4 flex items-center gap-3 rounded-xl bg-amber-50 p-4 text-sm text-amber-800">
                <Lock className="size-5 shrink-0" />
                <span>{locked.reason}. برای ادامه دوباره وارد شوید.</span>
              </div>
            ) : null}
            <h2 className="text-2xl font-bold text-ink">ورود به سیستم</h2>
            <p className="mt-1 text-sm text-slate-500">با حساب کاربری شخصی خود وارد شوید.</p>
          </div>
          <ErrorBox message={error} />
          <Field label="نام کاربری">
            <Input autoFocus={!locked} value={username} onChange={(e) => setUsername(e.target.value)} className="ltr text-left" autoComplete="username" />
          </Field>
          <Field label="رمز عبور">
            <Input autoFocus={!!locked} type="password" value={password} onChange={(e) => setPassword(e.target.value)} className="ltr text-left" autoComplete="current-password" />
          </Field>
          <Button type="submit" variant="primary" loading={busy} disabled={!username || !password} className="w-full" icon={<LogIn className="size-4" />}>
            ورود
          </Button>
          <p className="text-center text-xs text-slate-400">پس از چند تلاش ناموفق، حساب برای چند دقیقه قفل می‌شود.</p>
        </form>
      </div>
    </div>
  );
}
