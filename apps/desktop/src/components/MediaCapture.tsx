import { useCallback, useEffect, useRef, useState } from "react";
import { Camera, Fingerprint, Trash2, Upload, X } from "lucide-react";
import { Button, cx } from "./ui";
import { Modal } from "./Modal";
import { useToast } from "./Toast";
import { captureFrame, fileToImage, hasCamera, type CapturedImage } from "../lib/media";

/**
 * One image slot: the customer photographed at the counter, his tazkira, or the
 * scan of the signed paper invoice.
 *
 * The parent owns the value. On a brand-new invoice there is nothing to attach
 * an image to yet, so the data URL is held here until the invoice row exists and
 * the page uploads it — see `uploadPending` in NewInvoicePage.
 */
export interface MediaValue {
  /** Set once the image lives in the database. */
  id?: string;
  /** `data:image/jpeg;base64,...` — present while it is still only on screen. */
  dataUrl?: string;
  mime?: string;
  width?: number;
  height?: number;
}

export function MediaCapture({
  label,
  value,
  onChange,
  onRemove,
  hint,
  allowCamera = true,
  disabled,
  disabledNote,
  icon,
}: {
  label: string;
  value: MediaValue | null;
  onChange: (v: CapturedImage) => void;
  onRemove?: () => void;
  hint?: string;
  allowCamera?: boolean;
  disabled?: boolean;
  disabledNote?: string;
  icon?: React.ReactNode;
}) {
  const toast = useToast();
  const fileInput = useRef<HTMLInputElement>(null);
  const [cameraOpen, setCameraOpen] = useState(false);
  const cameraAvailable = allowCamera && hasCamera();

  const pick = async (file: File | undefined) => {
    if (!file) return;
    try {
      onChange(await fileToImage(file));
    } catch (e: any) {
      toast.error(e?.message ?? "خواندن تصویر ممکن نشد");
    }
    if (fileInput.current) fileInput.current.value = "";
  };

  return (
    <div className={cx("rounded-xl border border-slate-200 p-3", disabled && "bg-slate-50")}>
      <div className="mb-2 flex items-center gap-2 text-sm font-medium text-slate-700">
        {icon}
        {label}
      </div>

      <div className="relative grid h-36 place-items-center overflow-hidden rounded-lg bg-slate-100">
        {value?.dataUrl ? (
          <>
            <img src={value.dataUrl} alt={label} className="h-full w-full object-cover" />
            {onRemove && !disabled && (
              <button
                type="button"
                onClick={onRemove}
                title="حذف تصویر"
                className="absolute end-1.5 top-1.5 rounded-lg bg-white/90 p-1.5 text-slate-500 shadow hover:bg-red-50 hover:text-red-600"
              >
                <Trash2 className="size-4" />
              </button>
            )}
          </>
        ) : (
          <span className="px-3 text-center text-xs text-slate-400">
            {disabled ? (disabledNote ?? "در دسترس نیست") : "تصویری ثبت نشده"}
          </span>
        )}
      </div>

      {!disabled && (
        <div className="mt-2 flex flex-wrap gap-2">
          {cameraAvailable && (
            <Button size="sm" icon={<Camera className="size-4" />} onClick={() => setCameraOpen(true)}>
              گرفتن عکس
            </Button>
          )}
          <Button size="sm" icon={<Upload className="size-4" />} onClick={() => fileInput.current?.click()}>
            انتخاب فایل
          </Button>
          <input
            ref={fileInput}
            type="file"
            accept="image/*"
            className="hidden"
            aria-label={`${label} — انتخاب فایل`}
            onChange={(e) => pick(e.target.files?.[0])}
          />
        </div>
      )}
      {hint && <p className="mt-1.5 text-xs text-slate-500">{hint}</p>}

      <CameraModal
        open={cameraOpen}
        title={label}
        onClose={() => setCameraOpen(false)}
        onCapture={(img) => {
          onChange(img);
          setCameraOpen(false);
        }}
      />
    </div>
  );
}

/** The fingerprint slot, waiting for a scanner the shop does not have yet. */
export function FingerprintSlot() {
  return (
    <div className="rounded-xl border border-dashed border-slate-300 bg-slate-50 p-3">
      <div className="mb-2 flex items-center gap-2 text-sm font-medium text-slate-500">
        <Fingerprint className="size-4" />
        اثر انگشت
      </div>
      <div className="grid h-36 place-items-center rounded-lg bg-white/60 px-3 text-center text-xs text-slate-400">
        اسکنر انگشت وصل نیست
      </div>
      <p className="mt-1.5 text-xs text-slate-500">
        پس از نصب اسکنر در فروشگاه، اثر انگشت مشتری از همین‌جا ثبت می‌شود.
      </p>
    </div>
  );
}

function CameraModal({
  open,
  title,
  onClose,
  onCapture,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  onCapture: (img: CapturedImage) => void;
}) {
  const toast = useToast();
  const video = useRef<HTMLVideoElement>(null);
  const stream = useRef<MediaStream | null>(null);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [shot, setShot] = useState<CapturedImage | null>(null);
  // Bumped by "take another", which restarts the effect below.
  const [attempt, setAttempt] = useState(0);

  const stop = useCallback(() => {
    stream.current?.getTracks().forEach((t) => t.stop());
    stream.current = null;
    setReady(false);
  }, []);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setShot(null);
    setError(null);
    (async () => {
      try {
        // WebView2 raises its own one-time permission prompt here.
        const s = await navigator.mediaDevices.getUserMedia({ video: { width: 1280, height: 720 } });
        if (cancelled) {
          s.getTracks().forEach((t) => t.stop());
          return;
        }
        stream.current = s;
        if (video.current) {
          video.current.srcObject = s;
          await video.current.play().catch(() => {});
        }
        setReady(true);
      } catch {
        setError("دوربین در دسترس نیست یا اجازه داده نشده است. می‌توانید فایل تصویر را انتخاب کنید.");
      }
    })();
    return () => {
      cancelled = true;
      stop();
    };
  }, [open, attempt, stop]);

  const take = () => {
    try {
      if (!video.current) throw new Error("تصویر دوربین آماده نیست");
      setShot(captureFrame(video.current));
      // Release the camera as soon as there is a picture to look at.
      stop();
    } catch (e: any) {
      toast.error(e?.message ?? "گرفتن عکس ممکن نشد");
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={`گرفتن عکس — ${title}`}
      footer={
        <>
          {shot ? (
            <>
              <Button variant="primary" onClick={() => onCapture(shot)}>
                استفاده از این عکس
              </Button>
              <Button onClick={() => setAttempt((n) => n + 1)}>عکس دوباره</Button>
            </>
          ) : (
            <Button variant="primary" disabled={!ready} icon={<Camera className="size-4" />} onClick={take}>
              گرفتن عکس
            </Button>
          )}
          <Button variant="ghost" icon={<X className="size-4" />} onClick={onClose}>
            بستن
          </Button>
        </>
      }
    >
      {error ? (
        <div role="alert" className="rounded-lg bg-amber-50 px-4 py-3 text-sm text-amber-800 ring-1 ring-amber-200">
          {error}
        </div>
      ) : (
        <div className="grid place-items-center overflow-hidden rounded-xl bg-slate-900">
          {shot ? (
            <img src={shot.dataUrl} alt="عکس گرفته شده" className="max-h-[22rem]" />
          ) : (
            <video ref={video} playsInline muted className="max-h-[22rem] w-full object-contain" />
          )}
        </div>
      )}
      {!error && !shot && !ready && <p className="mt-3 text-center text-sm text-slate-500">در حال وصل شدن به دوربین...</p>}
    </Modal>
  );
}
