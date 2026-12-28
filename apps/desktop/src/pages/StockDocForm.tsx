import { useEffect, useState } from "react";
import { Save, Trash2 } from "lucide-react";
import { ApiError, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { faDigits, formatMoney, todayIso } from "../lib/format";
import { UNITS } from "../lib/labels";
import { Modal } from "../components/Modal";
import { DateInput, MoneyInput, NumberInput, PartPicker, WorkerInput, type PartOption } from "../components/inputs";
import { Button, ErrorBox, Field, Select, Textarea } from "../components/ui";

/**
 * The kinds of document this form writes.
 *
 * `dispatch` is deliberately absent: goods reach the shop through a request
 * the owner approves (`transfers.*`), so there is no screen here that moves
 * stock to the shop in one step.
 */
export type DocKind = "receipt" | "return_to_warehouse" | "adjustment" | "damage" | "loss";

interface Line extends PartOption {
  qty: number;
  unit_cost?: number | null;
}

const METHOD: Record<DocKind, string> = {
  receipt: "stock.receive",
  return_to_warehouse: "stock.return",
  adjustment: "stock.adjust",
  damage: "stock.adjust",
  loss: "stock.adjust",
};

const TITLE: Record<DocKind, string> = {
  receipt: "رسید جنس به انبار",
  return_to_warehouse: "برگشت از فروشگاه",
  adjustment: "تصحیح موجودی",
  damage: "ثبت ضایعات",
  loss: "ثبت مفقودی",
};

/**
 * One stock document: a date, who or where it concerns, and a list of parts.
 *
 * All five kinds share this form because they are the same shape of thing — the
 * differences are which extra field is asked for and whether a quantity may be
 * negative. Saving posts the whole document in one call, so the ledger never
 * ends up with half of it.
 */
export default function StockDocForm({
  kind,
  open,
  onClose,
  onSaved,
}: {
  kind: DocKind;
  open: boolean;
  onClose: () => void;
  onSaved: (doc: any) => void;
}) {
  const [date, setDate] = useState<string | null>(todayIso());
  const [worker, setWorker] = useState("");
  const [supplierId, setSupplierId] = useState("");
  const [note, setNote] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const suppliers = useRpc<any[]>("suppliers.list", {}, open && kind === "receipt");

  useEffect(() => {
    if (open) {
      setDate(todayIso());
      setWorker("");
      setSupplierId("");
      setNote("");
      setLines([]);
      setErr(null);
    }
  }, [open, kind]);

  const isAdjust = kind === "adjustment" || kind === "damage" || kind === "loss";
  // Only a plain correction can go either way; damage and a loss always take
  // stock out, and the sign is implied.
  const signed = kind === "adjustment";
  const costs = kind === "receipt";

  const add = (p: PartOption) =>
    setLines((ls) => (ls.some((l) => l.id === p.id) ? ls : [...ls, { ...p, qty: 1, unit_cost: null }]));
  const patch = (id: string, v: Partial<Line>) => setLines((ls) => ls.map((l) => (l.id === id ? { ...l, ...v } : l)));
  const drop = (id: string) => setLines((ls) => ls.filter((l) => l.id !== id));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const params: Record<string, unknown> = {
        doc_date: date,
        note: note.trim() || null,
        lines: lines.map((l) => ({ part_id: l.id, qty: l.qty, unit_cost: costs ? l.unit_cost ?? null : null })),
      };
      if (kind === "return_to_warehouse") params.worker_name = worker.trim() || null;
      if (kind === "receipt") params.supplier_id = supplierId || null;
      if (isAdjust) params.kind = kind;
      const res = await rpc<{ doc: any }>(METHOD[kind], params);
      onSaved(res.doc);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const total = lines.reduce((s, l) => s + (costs ? (l.unit_cost ?? 0) * l.qty : 0), 0);
  const canSave = lines.length > 0 && lines.every((l) => l.qty !== 0);

  return (
    <Modal open={open} onClose={onClose} size="xl" title={TITLE[kind]}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />

        <div className="grid gap-4 md:grid-cols-3">
          <Field label="تاریخ" required>
            <DateInput value={date} onChange={setDate} />
          </Field>
          {kind === "return_to_warehouse" && (
            <Field label="نام کارگر" hint="کسی که جنس را برگردانده" className="md:col-span-2">
              <WorkerInput value={worker} onChange={setWorker} />
            </Field>
          )}
          {kind === "receipt" && (
            <Field label="تأمین‌کننده" className="md:col-span-2">
              <Select value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
                <option value="">— بدون تأمین‌کننده (موجودی اولیه) —</option>
                {(suppliers.data ?? []).map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name}
                  </option>
                ))}
              </Select>
            </Field>
          )}
        </div>

        <div className="rounded-xl border border-slate-200">
          <div className="border-b border-slate-100 p-3">
            <PartPicker onPick={add} autoFocus />
            <p className="mt-2 text-xs text-slate-400">
              نام قطعه را بنویسید یا بارکد را با دستگاه بخوانید و Enter بزنید.
            </p>
          </div>
          {lines.length === 0 ? (
            <p className="p-5 text-center text-sm text-slate-400">هنوز قطعه‌ای اضافه نشده است.</p>
          ) : (
            <table className="w-full text-sm">
              <thead className="bg-slate-50 text-xs text-slate-500">
                <tr>
                  <th className="px-3 py-2 text-start font-medium">قطعه</th>
                  <th className="px-3 py-2 text-start font-medium">موجودی فعلی</th>
                  <th className="px-3 py-2 text-start font-medium">تعداد</th>
                  {costs && <th className="px-3 py-2 text-start font-medium">قیمت واحد</th>}
                  <th className="w-10" />
                </tr>
              </thead>
              <tbody>
                {lines.map((l) => (
                  <tr key={l.id} className="border-t border-slate-100">
                    <td className="px-3 py-2">
                      <div className="font-medium">{l.name_fa}</div>
                      <div className="ltr text-xs text-slate-400">{l.sku ?? l.code ?? ""}</div>
                    </td>
                    <td className="num px-3 py-2 text-slate-500">
                      {faDigits(l.on_hand ?? 0)} {UNITS[l.unit ?? "piece"] ?? ""}
                    </td>
                    <td className="px-3 py-2">
                      <NumberInput
                        value={l.qty}
                        onChange={(v) => patch(l.id, { qty: v ?? 0 })}
                        min={signed ? undefined : 1}
                        className="w-28"
                      />
                    </td>
                    {costs && (
                      <td className="px-3 py-2">
                        <MoneyInput value={l.unit_cost ?? null} onChange={(v) => patch(l.id, { unit_cost: v })} />
                      </td>
                    )}
                    <td className="px-3 py-2">
                      <button
                        type="button"
                        className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                        onClick={() => drop(l.id)}
                        aria-label="حذف سطر"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
              {costs && total > 0 && (
                <tfoot className="border-t border-slate-200 bg-slate-50">
                  <tr>
                    <td className="px-3 py-2 font-medium" colSpan={3}>
                      جمع
                    </td>
                    <td className="px-3 py-2 font-semibold" colSpan={2}>
                      {formatMoney(total)}
                    </td>
                  </tr>
                </tfoot>
              )}
            </table>
          )}
        </div>

        <Field
          label={isAdjust ? "دلیل" : "یادداشت"}
          required={isAdjust}
          hint={isAdjust ? "چرا موجودی تغییر می‌کند؟ این متن در سابقه می‌ماند." : undefined}
          error={err?.field === "note" ? err.message : null}
        >
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>

        {signed && (
          <p className="rounded-lg bg-amber-50 p-3 text-xs leading-6 text-amber-800">
            برای کم کردن از موجودی، تعداد را با علامت منفی بنویسید (مثلاً ۳−). موجودی هیچ‌وقت منفی نمی‌شود.
          </p>
        )}

        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={!canSave} icon={<Save className="size-4" />}>
            ثبت
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}
