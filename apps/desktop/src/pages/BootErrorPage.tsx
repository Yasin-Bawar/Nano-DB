import { useState } from "react";
import { AlertOctagon } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { Button, Card, ErrorBox } from "../components/ui";
import { ConfirmDialog } from "../components/Modal";
import { errorMessage } from "../lib/api";

/** Shown when the encrypted database cannot be opened. Offers safe recovery. */
export default function BootErrorPage({ error, onRetry }: { error: { code: string; message: string }; onRetry: () => void }) {
  const [confirm, setConfirm] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const keyProblem = error.code === "DB_KEY_MISSING" || error.code === "DB_KEY";
  return (
    <div className="grid h-full place-items-center bg-slate-100 p-8">
      <Card className="max-w-xl">
        <div className="space-y-4">
          <div className="flex items-center gap-3 text-red-600">
            <AlertOctagon className="size-8" />
            <h1 className="text-xl font-bold">پایگاه داده باز نشد</h1>
          </div>
          <p className="leading-8 text-slate-600">{error.message}</p>
          <ErrorBox message={err} />
          {keyProblem && (
            <p className="rounded-lg bg-slate-50 p-3 text-sm leading-7 text-slate-600">
              اگر این کمپیوتر به سرور مرکزی وصل بوده، می‌توانید با یک پایگاه داده خالی شروع کنید و اطلاعات را دوباره از سرور دریافت کنید. فایل فعلی حذف نمی‌شود و در پوشه برنامه نگهداری می‌گردد.
            </p>
          )}
          <div className="flex gap-2">
            <Button variant="primary" onClick={onRetry}>تلاش دوباره</Button>
            {keyProblem && <Button variant="danger" onClick={() => setConfirm(true)}>شروع با پایگاه داده جدید</Button>}
          </div>
        </div>
      </Card>
      <ConfirmDialog
        open={confirm}
        danger
        title="شروع با پایگاه داده جدید"
        message="پایگاه داده فعلی کنار گذاشته می‌شود (حذف نمی‌شود). سپس می‌توانید از نسخه پشتیبان بازیابی کنید یا به سرور مرکزی وصل شوید. ادامه می‌دهید؟"
        confirmLabel="ادامه"
        onClose={() => setConfirm(false)}
        onConfirm={async () => {
          try {
            await invoke("recovery_start_fresh");
            setConfirm(false);
            onRetry();
          } catch (e) {
            setErr(errorMessage((e as any)?.message ?? e));
          }
        }}
      />
    </div>
  );
}
