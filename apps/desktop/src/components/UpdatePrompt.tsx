import { useEffect, useRef, useState } from "react";
import { AlertTriangle, Download, RefreshCw, Sparkles } from "lucide-react";
import { Button } from "./ui";
import { Modal } from "./Modal";
import { isTauri } from "../lib/api";
import { formatBytes, faDigits } from "../lib/format";
import { updateErrorMessage } from "../lib/updater";

/**
 * Installs the new version, every time the application is opened.
 *
 * The shop never installs anything by hand and is never asked to choose: on
 * start-up the application asks the update feed, and if a newer signed build
 * is waiting it says so and will not be dismissed. One press of
 * «به‌روزرسانی حالا» downloads it, installs it and restarts — there is nothing
 * else to click, and no "later".
 *
 * The one deliberate exception is failure. A shop with no internet, or a
 * download that dies half way, must still be able to write invoices, so after
 * an attempt fails the dialog offers a way past it. Refusing to open at all
 * would turn a missed update into a closed shop.
 *
 * Finding nothing is silent: a feed that is unreachable, or that has no
 * release yet, must never greet the morning with an error.
 */

/** Wait before looking, so the check never delays the first screen. */
const DELAY_MS = 2_000;

type Phase = "idle" | "available" | "downloading" | "installing" | "failed";

export function UpdatePrompt() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [update, setUpdate] = useState<any>(null);
  const [progress, setProgress] = useState<{ got: number; total: number | null }>({ got: 0, total: null });
  const [error, setError] = useState<string | null>(null);
  // Set once the person has been let past a failed attempt; keeps the dialog
  // down for the rest of this run rather than re-appearing over their work.
  const [skipped, setSkipped] = useState(false);
  const started = useRef(false);

  useEffect(() => {
    if (!isTauri()) return;
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        const { check } = await import("@tauri-apps/plugin-updater");
        const found = await check();
        if (!cancelled && found) {
          setUpdate(found);
          setPhase("available");
        }
      } catch {
        // Offline, or nothing released yet. Settings still has a manual check.
      }
    }, DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, []);

  /**
   * Download, install and restart in one go.
   *
   * On Windows the installer cannot replace files while the application is
   * running, so Tauri closes it as part of installing. `relaunch` is reached
   * only when that has not already happened, which is why nothing follows it:
   * either the process is gone, or it is about to be.
   */
  const install = async () => {
    if (started.current) return; // Double press must not start two downloads.
    started.current = true;
    setError(null);
    setPhase("downloading");
    try {
      let got = 0;
      await update.downloadAndInstall((ev: any) => {
        if (ev.event === "Started") setProgress({ got: 0, total: ev.data.contentLength ?? null });
        if (ev.event === "Progress") {
          got += ev.data.chunkLength;
          setProgress((prev) => ({ ...prev, got }));
        }
        if (ev.event === "Finished") setPhase("installing");
      });
      setPhase("installing");
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (e: any) {
      started.current = false;
      setError(updateErrorMessage(e) ?? (e?.message ?? String(e)));
      setPhase("failed");
    }
  };

  if (phase === "idle" || skipped) return null;
  const pct = progress.total ? Math.round((progress.got / progress.total) * 100) : null;
  // Once the bytes are moving, nothing may interrupt.
  const busy = phase === "downloading" || phase === "installing";

  return (
    <Modal
      open
      mandatory
      onClose={() => {}}
      size="sm"
      title={
        <span className="flex items-center gap-2">
          <Sparkles className="size-5 text-brand-600" />
          نسخه جدید NANO آماده است
        </span>
      }
      footer={
        <>
          <Button
            variant="primary"
            loading={busy}
            disabled={busy}
            data-autofocus
            icon={phase === "failed" ? <RefreshCw className="size-4" /> : <Download className="size-4" />}
            onClick={install}
          >
            {phase === "failed" ? "تلاش دوباره" : "به‌روزرسانی حالا"}
          </Button>
          {phase === "failed" && (
            <Button variant="ghost" onClick={() => setSkipped(true)}>
              فعلاً ادامه می‌دهم
            </Button>
          )}
        </>
      }
    >
      <div className="space-y-3 text-sm">
        <p>
          نسخه <span className="font-semibold ltr">{update?.version}</span> منتشر شده است. برای ادامه کار باید برنامه
          به‌روزرسانی شود.
        </p>

        {update?.body && (
          <div className="rounded-lg bg-slate-50 p-3">
            <div className="mb-1 font-medium text-slate-700">تغییرات این نسخه</div>
            <pre className="whitespace-pre-wrap font-[inherit] text-slate-600">{update.body}</pre>
          </div>
        )}

        {busy && (
          <div>
            <div className="mb-1 flex justify-between text-xs text-slate-500">
              <span>{phase === "installing" ? "در حال نصب..." : "در حال دانلود..."}</span>
              <span>
                {phase === "installing" ? "" : pct !== null ? `${faDigits(pct)}٪` : formatBytes(progress.got)}
              </span>
            </div>
            <div className="h-2 overflow-hidden rounded-full bg-slate-100">
              <div
                className={
                  phase === "installing"
                    ? "h-2 w-full animate-pulse rounded-full bg-brand-600"
                    : "h-2 rounded-full bg-brand-600 transition-[width]"
                }
                style={phase === "installing" ? undefined : { width: `${pct ?? 5}%` }}
              />
            </div>
          </div>
        )}

        {error && (
          <p role="alert" className="flex items-start gap-2 rounded-lg bg-red-50 px-3 py-2 text-red-700">
            <AlertTriangle className="mt-0.5 size-4 shrink-0" />
            <span>{error}</span>
          </p>
        )}

        <p className="text-xs leading-6 text-slate-500">
          {busy
            ? "برنامه پس از نصب خودش دوباره باز می‌شود. لطفاً آن را نبندید."
            : "با یک کلیک دانلود، نصب و راه‌اندازی دوباره انجام می‌شود. فایل با امضای دیجیتال NANO بررسی می‌شود و اطلاعات فروشگاه دست‌نخورده باقی می‌ماند."}
        </p>
      </div>
    </Modal>
  );
}
