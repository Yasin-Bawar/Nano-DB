import { useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { AlertTriangle, X } from "lucide-react";
import { Button, Field, Input, cx } from "./ui";

export function Modal({
  open,
  onClose,
  title,
  children,
  footer,
  size = "md",
  mandatory = false,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  size?: "sm" | "md" | "lg" | "xl";
  /**
   * Remove every way out except the buttons in the footer: no close cross, no
   * Escape, no click on the backdrop. For the rare dialog that must be
   * answered — a required update — rather than merely dismissed.
   */
  mandatory?: boolean;
}) {
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const prev = document.activeElement as HTMLElement | null;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !mandatory) {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    // Focus the first form control for keyboard users.
    setTimeout(() => {
      const first = panel.current?.querySelector<HTMLElement>("input:not([type=hidden]):not([disabled]), select, textarea, button[data-autofocus]");
      first?.focus();
    }, 0);
    return () => {
      window.removeEventListener("keydown", onKey);
      prev?.focus?.();
    };
  }, [open, onClose, mandatory]);
  if (!open) return null;
  const width = { sm: "max-w-md", md: "max-w-2xl", lg: "max-w-4xl", xl: "max-w-6xl" }[size];
  return createPortal(
    <div className="fixed inset-0 z-50 flex items-start justify-center overflow-y-auto bg-slate-900/50 p-6 backdrop-blur-[1px]" onMouseDown={(e) => !mandatory && e.target === e.currentTarget && onClose()}>
      <div ref={panel} role="dialog" aria-modal="true" className={cx("mt-10 w-full rounded-2xl bg-white shadow-2xl", width)}>
        <header className="flex items-center justify-between border-b border-slate-100 px-6 py-4">
          <h2 className="text-lg font-semibold text-ink">{title}</h2>
          {!mandatory && (
            <button onClick={onClose} className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600" aria-label="بستن">
              <X className="size-5" />
            </button>
          )}
        </header>
        <div className="px-6 py-5">{children}</div>
        {footer && <footer className="flex flex-row-reverse flex-wrap justify-start gap-2 border-t border-slate-100 bg-slate-50/60 px-6 py-3 rounded-b-2xl">{footer}</footer>}
      </div>
    </div>,
    document.body,
  );
}

/**
 * Confirmation dialog for important operations. With `requireReason` the user
 * must type a reason (used for voiding invoices and payments).
 */
export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel = "تأیید",
  danger,
  requireReason,
  onConfirm,
  onClose,
}: {
  open: boolean;
  title: string;
  message: ReactNode;
  confirmLabel?: string;
  danger?: boolean;
  requireReason?: boolean;
  onConfirm: (reason: string) => Promise<void> | void;
  onClose: () => void;
}) {
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) setReason("");
  }, [open]);
  const submit = async () => {
    if (requireReason && !reason.trim()) return;
    setBusy(true);
    try {
      await onConfirm(reason.trim());
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      size="sm"
      title={
        <span className="flex items-center gap-2">
          {danger && <AlertTriangle className="size-5 text-red-500" />}
          {title}
        </span>
      }
      footer={
        <>
          <Button variant={danger ? "danger" : "primary"} loading={busy} disabled={requireReason && !reason.trim()} onClick={submit} data-autofocus>
            {confirmLabel}
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </>
      }
    >
      <div className="space-y-4 text-sm leading-7 text-slate-600">
        <div>{message}</div>
        {requireReason && (
          <Field label="دلیل" required>
            <Input value={reason} onChange={(e) => setReason(e.target.value)} onKeyDown={(e) => e.key === "Enter" && submit()} />
          </Field>
        )}
      </div>
    </Modal>
  );
}
