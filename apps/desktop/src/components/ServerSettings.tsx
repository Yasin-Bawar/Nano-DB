import { useState } from "react";
import { ChevronDown, Database } from "lucide-react";
import { Field, Input } from "./ui";

export interface ServerInfo {
  configured: boolean;
  builtin: boolean;
  url: string | null;
  shop_id: string | null;
  shop_name: string | null;
}

export interface ServerParams {
  server_url?: string;
  api_key?: string;
}

/**
 * Online database (Supabase project) address and public key. Hidden behind
 * "advanced" when the application was built with a default project.
 */
export function ServerSettings({ server, value, onChange }: { server: ServerInfo | undefined; value: ServerParams; onChange: (v: ServerParams) => void }) {
  const needed = !server?.configured;
  const [open, setOpen] = useState(needed);
  return (
    <div className="rounded-xl border border-slate-200 bg-white">
      <button type="button" onClick={() => setOpen(!open)} className="flex w-full items-center gap-2 px-4 py-3 text-sm font-medium text-slate-700">
        <Database className="size-4 text-slate-400" />
        پایگاه داده آنلاین
        <span className="ltr ms-2 truncate text-xs font-normal text-slate-400">{value.server_url || server?.url || "تنظیم نشده"}</span>
        <ChevronDown className={`ms-auto size-4 transition ${open ? "rotate-180" : ""}`} />
      </button>
      {open && (
        <div className="grid gap-4 border-t border-slate-100 p-4 md:grid-cols-2">
          <Field label="آدرس پروژه Supabase" required={needed} hint="مثال: https://abcdefgh.supabase.co">
            <Input value={value.server_url ?? ""} onChange={(e) => onChange({ ...value, server_url: e.target.value })} className="ltr text-left" placeholder="https://" />
          </Field>
          <Field label="کلید عمومی (publishable / anon)" required={needed} hint="هرگز کلید service_role یا secret را وارد نکنید.">
            <Input value={value.api_key ?? ""} onChange={(e) => onChange({ ...value, api_key: e.target.value })} className="ltr text-left" autoComplete="off" />
          </Field>
          {!needed && <p className="text-xs text-slate-500 md:col-span-2">خالی بگذارید تا از پایگاه داده پیش‌فرض برنامه استفاده شود.</p>}
        </div>
      )}
    </div>
  );
}

/** Only send the fields that were filled in. */
export function serverParams(v: ServerParams): ServerParams {
  const url = v.server_url?.trim();
  const key = v.api_key?.trim();
  return url && url !== "https://" ? { server_url: url, api_key: key } : key ? { api_key: key } : {};
}
