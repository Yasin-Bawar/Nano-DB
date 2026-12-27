import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Plus, Save, ShoppingCart, Trash2 } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatMoney, formatNumber, todayIso } from "../lib/format";
import { PURCHASE_STATUS, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { Modal } from "../components/Modal";
import { DateInput, MoneyInput, NumberInput, PartPicker, SearchInput, type PartOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Button, EmptyState, ErrorBox, Field, Input, PageHeader, Select, StatusBadge, Textarea } from "../components/ui";

export default function PurchasesPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("");
  const [preset, setPreset] = useState("90");
  const [range, setRange] = useState<Range>(presetRange("90"));
  const [creating, setCreating] = useState(false);
  const dq = useDebounced(q);

  const { data, loading, error, reload } = useRpc<{ rows: any[]; total: number }>("purchases.list", {
    q: dq,
    status: status || null,
    from: range.from,
    to: range.to,
    limit: 500,
  });

  return (
    <div>
      <PageHeader
        title="خرید و رسید"
        subtitle={data ? `${formatNumber(data.total)} خرید` : undefined}
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="شماره خرید، تأمین‌کننده..." autoFocus />
            {can("purchasing.edit") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setCreating(true)}>
                خرید جدید
              </Button>
            )}
          </>
        }
      />

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-48">
          <option value="">همه وضعیت‌ها</option>
          {Object.entries(PURCHASE_STATUS).map(([k, v]) => (
            <option key={k} value={k}>
              {v.label}
            </option>
          ))}
        </Select>
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(pr, r) => {
            setPreset(pr);
            setRange(r);
          }}
        />
      </div>

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/purchases/${r.id}`)}
        empty="خریدی در این بازه نیست"
        columns={[
          { key: "doc_no", header: "شماره", render: (r) => <span className="ltr text-xs font-medium">{r.doc_no}</span> },
          { key: "purchase_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.purchase_date) },
          { key: "supplier_name", header: "تأمین‌کننده", render: (r) => r.supplier_name ?? "—" },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={PURCHASE_STATUS} value={r.status} /> },
          {
            key: "qty",
            header: "رسیده / سفارش",
            align: "end",
            render: (r) => (
              <span className="num">
                {faDigits(r.qty_received)} / {faDigits(r.qty_ordered)}
              </span>
            ),
          },
          { key: "total", header: "ارزش", align: "end", sortable: true, render: (r) => formatMoney(r.total) },
          { key: "supplier_ref", header: "مرجع", render: (r) => (r.supplier_ref ? <span className="ltr text-xs">{r.supplier_ref}</span> : "—") },
        ]}
      />

      {!loading && data?.rows.length === 0 && (
        <EmptyState icon={<ShoppingCart className="size-8" />} title="خریدی ثبت نشده">
          خرید را ثبت کنید تا وقتی جنس رسید، رسید آن را در همین صفحه وارد کنید. برای جنسی که بدون سفارش می‌رسد، از
          «رسید جنس» در حرکات انبار استفاده کنید.
        </EmptyState>
      )}

      <PurchaseForm
        open={creating}
        onClose={() => setCreating(false)}
        onSaved={(p) => {
          setCreating(false);
          reload();
          toast.success(`خرید ${p.doc_no} ثبت شد`);
          navigate(`/purchases/${p.id}`);
        }}
      />
    </div>
  );
}

interface Line extends PartOption {
  qty_ordered: number;
  unit_cost?: number | null;
}

/**
 * A purchase order: who it is from and what was ordered.
 *
 * Ordering creates no stock. Stock appears only when a delivery is recorded
 * against the order, which posts an ordinary receipt into the ledger.
 */
export function PurchaseForm({
  open,
  purchase,
  onClose,
  onSaved,
}: {
  open: boolean;
  purchase?: { id: string; supplier_id?: string; purchase_date?: string; supplier_ref?: string; notes?: string; items?: any[] } | null;
  onClose: () => void;
  onSaved: (p: { id: string; doc_no: string }) => void;
}) {
  const [supplierId, setSupplierId] = useState("");
  const [date, setDate] = useState<string | null>(todayIso());
  const [ref, setRef] = useState("");
  const [notes, setNotes] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const suppliers = useRpc<any[]>("suppliers.list", {}, open);

  useEffect(() => {
    if (!open) return;
    setErr(null);
    setSupplierId(purchase?.supplier_id ?? "");
    setDate(purchase?.purchase_date ?? todayIso());
    setRef(purchase?.supplier_ref ?? "");
    setNotes(purchase?.notes ?? "");
    setLines(
      (purchase?.items ?? []).map((i) => ({
        id: i.part_id,
        name_fa: i.part_name,
        sku: i.sku,
        unit: i.unit,
        qty_ordered: i.qty_ordered,
        unit_cost: i.unit_cost,
      })),
    );
  }, [open, purchase]);

  const add = (p: PartOption) =>
    setLines((ls) => (ls.some((l) => l.id === p.id) ? ls : [...ls, { ...p, qty_ordered: 1, unit_cost: p.id ? null : null }]));
  const patch = (id: string, v: Partial<Line>) => setLines((ls) => ls.map((l) => (l.id === id ? { ...l, ...v } : l)));
  const drop = (id: string) => setLines((ls) => ls.filter((l) => l.id !== id));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const res = await rpc<{ id: string; doc_no: string }>("purchases.save", {
        ...(purchase?.id ? { id: purchase.id } : {}),
        supplier_id: supplierId,
        purchase_date: date,
        supplier_ref: ref.trim() || null,
        notes: notes.trim() || null,
        items: lines.map((l) => ({ part_id: l.id, qty_ordered: l.qty_ordered, unit_cost: l.unit_cost ?? null })),
      });
      onSaved(res);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const total = lines.reduce((s, l) => s + (l.unit_cost ?? 0) * l.qty_ordered, 0);

  return (
    <Modal open={open} onClose={onClose} size="xl" title={purchase?.id ? "ویرایش خرید" : "خرید جدید"}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <div className="grid gap-4 md:grid-cols-3">
          <Field label="تأمین‌کننده" required error={err?.field === "supplier_id" ? err.message : null}>
            <Select value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
              <option value="">— انتخاب کنید —</option>
              {(suppliers.data ?? []).map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="تاریخ" required>
            <DateInput value={date} onChange={setDate} />
          </Field>
          <Field label="مرجع تأمین‌کننده" hint="شماره فاکتور یا بل تأمین‌کننده">
            <Input value={ref} onChange={(e) => setRef(e.target.value)} className="ltr text-left" />
          </Field>
        </div>

        <div className="rounded-xl border border-slate-200">
          <div className="border-b border-slate-100 p-3">
            <PartPicker onPick={add} />
          </div>
          {lines.length === 0 ? (
            <p className="p-5 text-center text-sm text-slate-400">هنوز قطعه‌ای اضافه نشده است.</p>
          ) : (
            <table className="w-full text-sm">
              <thead className="bg-slate-50 text-xs text-slate-500">
                <tr>
                  <th className="px-3 py-2 text-start font-medium">قطعه</th>
                  <th className="px-3 py-2 text-start font-medium">تعداد سفارش</th>
                  <th className="px-3 py-2 text-start font-medium">قیمت واحد</th>
                  <th className="px-3 py-2 text-end font-medium">جمع</th>
                  <th className="w-10" />
                </tr>
              </thead>
              <tbody>
                {lines.map((l) => (
                  <tr key={l.id} className="border-t border-slate-100">
                    <td className="px-3 py-2">
                      <div className="font-medium">{l.name_fa}</div>
                      <div className="ltr text-xs text-slate-400">{l.sku ?? ""}</div>
                    </td>
                    <td className="px-3 py-2">
                      <NumberInput
                        value={l.qty_ordered}
                        onChange={(v) => patch(l.id, { qty_ordered: v ?? 1 })}
                        min={1}
                        className="w-28"
                      />
                    </td>
                    <td className="px-3 py-2">
                      <MoneyInput value={l.unit_cost ?? null} onChange={(v) => patch(l.id, { unit_cost: v })} />
                    </td>
                    <td className="px-3 py-2 text-end">{formatMoney((l.unit_cost ?? 0) * l.qty_ordered)}</td>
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
              <tfoot className="border-t border-slate-200 bg-slate-50">
                <tr>
                  <td className="px-3 py-2 font-medium" colSpan={3}>
                    جمع کل
                  </td>
                  <td className="px-3 py-2 text-end font-semibold">{formatMoney(total)}</td>
                  <td />
                </tr>
              </tfoot>
            </table>
          )}
        </div>

        <Field label="یادداشت">
          <Textarea value={notes} onChange={(e) => setNotes(e.target.value)} />
        </Field>
        <p className="rounded-lg bg-slate-50 p-3 text-xs leading-6 text-slate-600">
          ثبت خرید موجودی را تغییر نمی‌دهد. موجودی وقتی زیاد می‌شود که در صفحه همین خرید، رسید جنس را وارد کنید.
        </p>
        <div className="flex gap-2">
          <Button
            type="submit"
            variant="primary"
            loading={busy}
            disabled={!supplierId || lines.length === 0}
            icon={<Save className="size-4" />}
          >
            ذخیره
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}

/** Record what actually turned up against an order. Partial is normal. */
export function ReceiveModal({
  open,
  purchaseId,
  items,
  onClose,
  onSaved,
}: {
  open: boolean;
  purchaseId: string;
  items: any[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const [qty, setQty] = useState<Record<string, number>>({});
  const [date, setDate] = useState<string | null>(todayIso());
  const [note, setNote] = useState("");
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setErr(null);
    setDate(todayIso());
    setNote("");
    // Default to everything still outstanding: the common case is that the
    // rest of the order arrived.
    setQty(Object.fromEntries(items.map((i) => [i.part_id, Math.max(0, i.qty_ordered - i.qty_received)])));
  }, [open, items]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const lines = items
        .map((i) => ({ part_id: i.part_id, qty: qty[i.part_id] ?? 0 }))
        .filter((l) => l.qty > 0);
      await rpc("purchases.receive", { purchase_id: purchaseId, doc_date: date, note: note.trim() || null, lines });
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const any = items.some((i) => (qty[i.part_id] ?? 0) > 0);

  return (
    <Modal open={open} onClose={onClose} size="lg" title="ثبت رسید جنس">
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <Field label="تاریخ رسید" required>
          <DateInput value={date} onChange={setDate} />
        </Field>
        <table className="w-full text-sm">
          <thead className="bg-slate-50 text-xs text-slate-500">
            <tr>
              <th className="px-3 py-2 text-start font-medium">قطعه</th>
              <th className="px-3 py-2 text-start font-medium">باقی‌مانده</th>
              <th className="px-3 py-2 text-start font-medium">رسیده</th>
            </tr>
          </thead>
          <tbody>
            {items.map((i) => {
              const left = Math.max(0, i.qty_ordered - i.qty_received);
              return (
                <tr key={i.part_id} className="border-t border-slate-100">
                  <td className="px-3 py-2">
                    <div className="font-medium">{i.part_name}</div>
                    <div className="ltr text-xs text-slate-400">{i.sku ?? ""}</div>
                  </td>
                  <td className="num px-3 py-2 text-slate-500">
                    {faDigits(left)} {UNITS[i.unit] ?? ""}
                  </td>
                  <td className="px-3 py-2">
                    <NumberInput
                      value={qty[i.part_id] ?? 0}
                      onChange={(v) => setQty((s) => ({ ...s, [i.part_id]: Math.min(v ?? 0, left) }))}
                      min={0}
                      max={left}
                      className="w-28"
                    />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <Field label="یادداشت">
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>
        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={!any}>
            ثبت رسید
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}
