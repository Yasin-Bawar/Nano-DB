import { useState } from "react";
import { Pencil, Plus, Receipt, Trash2 } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatMoney, todayIso } from "../lib/format";
import { EXPENSE_CATEGORIES, PAYMENT_METHODS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog, Modal } from "../components/Modal";
import { DateRangeFilter, presetRange } from "../components/DateRange";
import { DateInput, MoneyInput, SearchInput } from "../components/inputs";
import { HBarList } from "../components/HBarList";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, EmptyState, ErrorBox, Field, Input, PageHeader, Select, Textarea } from "../components/ui";

interface Expense {
  id?: string;
  doc_no?: string;
  expense_date?: string | null;
  category?: string;
  amount?: number | null;
  paid_to?: string | null;
  method?: string;
  note?: string | null;
  recorded_by_name?: string | null;
}

/**
 * Rent, power, wages, transport — what it costs to keep the shop open.
 *
 * None of it is the price of goods, so none of it touches the stock ledger. It
 * is kept because without it the «سود» on the accounting page would be the
 * margin on a price list rather than what the business actually made.
 */
export default function ExpensesPage() {
  const { can } = useAuth();
  const toast = useToast();
  const [q, setQ] = useState("");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState(presetRange("30"));
  const [editing, setEditing] = useState<Expense | null | undefined>(undefined);
  const [removing, setRemoving] = useState<Expense | null>(null);
  const dq = useDebounced(q);

  const { data, loading, error, reload } = useRpc<{
    rows: Expense[];
    by_category: { category: string; amount: number; entries: number }[];
    total: number;
  }>("expenses.list", { q: dq, from: range.from, to: range.to });

  const remove = async () => {
    if (!removing?.id) return;
    try {
      await rpc("expenses.delete", { id: removing.id });
      toast.success("مصرف حذف شد");
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title="مصارف"
        subtitle="کرایه، برق، معاش و هر خرجی که قیمت جنس نیست"
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="پرداخت به، شماره سند یا یادداشت..." />
            {can("expenses.edit") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEditing(null)}>
                ثبت مصرف
              </Button>
            )}
          </>
        }
      />

      <div className="mb-4">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(p, r) => {
            setPreset(p);
            setRange(r);
          }}
        />
      </div>

      <div className="mb-4 grid gap-4 lg:grid-cols-3">
        <Card>
          <div className="text-sm text-slate-500">مجموع مصارف این دوره</div>
          <div className="num text-3xl font-bold text-amber-700">{formatMoney(data?.total ?? 0)}</div>
          <div className="mt-1 text-xs text-slate-500">{faDigits(data?.rows.length ?? 0)} سند</div>
        </Card>
        <Card title="به تفکیک نوع" className="lg:col-span-2">
          <HBarList
            money
            rows={(data?.by_category ?? []).map((c) => ({
              label: EXPENSE_CATEGORIES[c.category] ?? c.category,
              value: c.amount,
              sub: `${faDigits(c.entries)} سند`,
            }))}
          />
        </Card>
      </div>

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        empty="در این دوره مصرفی ثبت نشده است"
        columns={[
          { key: "expense_date", header: "تاریخ", render: (r) => (r.expense_date ? formatDate(r.expense_date) : "—") },
          {
            key: "category",
            header: "نوع",
            render: (r) => <Badge tone="amber">{EXPENSE_CATEGORIES[r.category ?? "other"] ?? r.category}</Badge>,
          },
          {
            key: "paid_to",
            header: "پرداخت به",
            render: (r) => (
              <div>
                <div>{r.paid_to || "—"}</div>
                {r.note && <div className="text-xs text-slate-500">{r.note}</div>}
              </div>
            ),
          },
          { key: "method", header: "روش", render: (r) => PAYMENT_METHODS[r.method ?? "cash"] ?? r.method },
          {
            key: "amount",
            header: "مبلغ",
            align: "end",
            render: (r) => <span className="num font-medium">{formatMoney(r.amount ?? 0)}</span>,
          },
          {
            key: "actions",
            header: "",
            render: (r) =>
              can("expenses.edit") ? (
                <div className="flex gap-1">
                  <button
                    type="button"
                    onClick={() => setEditing(r)}
                    className="rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-brand-700"
                    aria-label="ویرایش"
                  >
                    <Pencil className="size-4" />
                  </button>
                  <button
                    type="button"
                    onClick={() => setRemoving(r)}
                    className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                    aria-label="حذف"
                  >
                    <Trash2 className="size-4" />
                  </button>
                </div>
              ) : null,
          },
        ]}
      />

      {data && data.rows.length === 0 && !q && (
        <EmptyState icon={<Receipt className="size-10" />} title="هنوز مصرفی ثبت نشده است">
          کرایه دکان، بل برق و معاش کارگران را اینجا ثبت کنید تا سود واقعی درست حساب شود.
        </EmptyState>
      )}

      <ExpenseForm
        expense={editing}
        open={editing !== undefined}
        onClose={() => setEditing(undefined)}
        onSaved={() => {
          setEditing(undefined);
          reload();
        }}
      />
      <ConfirmDialog
        open={!!removing}
        title="حذف مصرف"
        message={removing ? `سند ${removing.doc_no} به مبلغ ${formatMoney(removing.amount ?? 0)} حذف شود؟` : ""}
        confirmLabel="حذف کن"
        danger
        onClose={() => setRemoving(null)}
        onConfirm={async () => {
          setRemoving(null);
          await remove();
        }}
      />
    </div>
  );
}

function ExpenseForm({
  expense,
  open,
  onClose,
  onSaved,
}: {
  expense: Expense | null | undefined;
  open: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [row, setRow] = useState<Expense>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  const [lastOpen, setLastOpen] = useState(false);
  if (open !== lastOpen) {
    setLastOpen(open);
    if (open) {
      setRow(expense ?? { expense_date: todayIso(), category: "other", method: "cash" });
      setErr(null);
    }
  }

  const patch = (v: Partial<Expense>) => setRow((r) => ({ ...r, ...v }));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      await rpc("expenses.save", {
        id: row.id ?? null,
        expense_date: row.expense_date,
        category: row.category,
        amount: row.amount,
        paid_to: row.paid_to ?? null,
        method: row.method,
        note: row.note ?? null,
      });
      toast.success(row.id ? "مصرف ویرایش شد" : "مصرف ثبت شد");
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const fieldError = (f: string) => (err?.field === f ? err.message : null);

  return (
    <Modal open={open} onClose={onClose} size="lg" title={row.id ? "ویرایش مصرف" : "ثبت مصرف"}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <div className="grid gap-4 md:grid-cols-2">
          <Field label="تاریخ" required>
            <DateInput value={row.expense_date ?? null} onChange={(v) => patch({ expense_date: v })} />
          </Field>
          <Field label="نوع مصرف" required error={fieldError("category")}>
            <Select value={row.category ?? "other"} onChange={(e) => patch({ category: e.target.value })}>
              {Object.entries(EXPENSE_CATEGORIES).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="مبلغ" required error={fieldError("amount")}>
            <MoneyInput value={row.amount ?? null} onChange={(v) => patch({ amount: v })} />
          </Field>
          <Field label="روش پرداخت">
            <Select value={row.method ?? "cash"} onChange={(e) => patch({ method: e.target.value })}>
              {Object.entries(PAYMENT_METHODS)
                .filter(([k]) => k !== "credit")
                .map(([k, label]) => (
                  <option key={k} value={k}>
                    {label}
                  </option>
                ))}
            </Select>
          </Field>
          <Field
            label="پرداخت به"
            hint="نام شخص یا اداره — لازم نیست تأمین‌کننده باشد"
            className="md:col-span-2"
            error={fieldError("paid_to")}
          >
            <Input value={row.paid_to ?? ""} onChange={(e) => patch({ paid_to: e.target.value })} />
          </Field>
          <Field label="یادداشت" className="md:col-span-2">
            <Textarea rows={2} value={row.note ?? ""} onChange={(e) => patch({ note: e.target.value })} />
          </Field>
        </div>
        <div className="flex justify-end gap-2 border-t border-slate-100 pt-4">
          <Button type="button" onClick={onClose}>
            انصراف
          </Button>
          <Button type="submit" variant="primary" loading={busy} disabled={!row.amount || row.amount <= 0}>
            ذخیره
          </Button>
        </div>
      </form>
    </Modal>
  );
}
