import { useState } from "react";
import { QrCode } from "lucide-react";
import { ApiError, rpc } from "../lib/api";
import { useToast } from "./Toast";
import { Button } from "./ui";
import PartLabels, { type PartLabel } from "../print/PartLabels";
import { printNow } from "../print/PrintArea";

/**
 * Print QR shelf labels for one or more parts.
 *
 * The codes are built by the core on demand rather than stored, so the label
 * always carries the part's current number: nothing here can go stale, and
 * there is no image to synchronize.
 */
export default function LabelPrintButton({
  ids,
  label = "چاپ لیبل QR",
  variant = "secondary",
  size,
}: {
  ids: string[];
  label?: string;
  variant?: "primary" | "secondary";
  size?: "sm" | "md";
}) {
  const toast = useToast();
  const [rows, setRows] = useState<PartLabel[] | null>(null);
  const [busy, setBusy] = useState(false);

  const print = async () => {
    if (!ids.length) {
      toast.error("قطعه‌ای برای چاپ انتخاب نشده است");
      return;
    }
    setBusy(true);
    try {
      const res = await rpc<{ rows: PartLabel[] }>("parts.labels", { ids });
      setRows(res.rows);
      // The print area has to be in the document before the dialog opens, so
      // the call is deferred by a tick inside `printNow`.
      printNow();
    } catch (e) {
      toast.error((e as ApiError).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Button variant={variant} size={size} loading={busy} icon={<QrCode className="size-4" />} onClick={print}>
        {label}
      </Button>
      {rows && <PartLabels rows={rows} />}
    </>
  );
}
