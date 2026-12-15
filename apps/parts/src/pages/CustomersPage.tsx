import { useState } from "react";
import { Plus, Users } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { CUSTOMER_KINDS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { MoneyInput, SearchInput } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Badge, Button, EmptyState, ErrorBox, Field, Input, PageHeader, Select, Textarea } from "../components/ui";

export interface Customer {
  id?: string;
  code?: string | null;
  full_name?: string;
  father_name?: string | null;
  phone?: string | null;
  phone2?: string | null;
  address?: string | null;
  notes?: string | null;
  shop_name?: string | null;
  customer_kind?: string | null;
  credit_limit?: number | null;
  sale_count?: number;
  last_sale_date?: string | null;
  balance?: number;
}

/**
 * The people the counter sells to: walk-ins, repair shops and resellers.
 *
 * The same list the motorcycle application uses — one person, one phone number
 * and one debt, whichever side of the business he deals with.
 */
export default function CustomersPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const [q, setQ] = useState("");
  const [editing, setEditing] = useState<Customer | null | undefined>(undefined);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<{ rows: Customer[]; total: number }>("customers.list", { q: dq });

  return (
    <div>
      <PageHeader
        title="مشتریان"
        subtitle={data ? `${faDigits(data.total)} مشتری` : undefined}
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="نام، دکان یا شماره تماس..." autoFocus />
            {can("customers.edit") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEditing(null)}>
                مشتری جدید
              </Button>
            )}
          </>
        }
      />
      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        empty="مشتری‌ای پیدا نشد"
        onRowClick={(r) => r.id && navigate(`/customers/${r.id}`)}
        columns={[
          {
            key: "full_name",
            header: "نام",
            render: (r) => (
              <div>
                <div className="font-medium">{r.full_name}</div>
                {r.shop_name && <div className="text-xs text-slate-400">{r.shop_name}</div>}
              </div>
            ),
          },
          {
            key: "phone",
            header: "تماس",
            render: (r) => <span className="ltr text-slate-600">{r.phone ?? "—"}</span>,
          },
          {
            key: "customer_kind",
            header: "نوع",
            render: (r) => <Badge tone="slate">{CUSTOMER_KINDS[r.customer_kind ?? "retail"] ?? "پرچون"}</Badge>,
          },
          {
            key: "sale_count",
            header: "خریدها",
            align: "center",
            render: (r) => <span className="num">{faDigits(r.sale_count ?? 0)}</span>,
          },
          {
            key: "last_sale_date",
            header: "آخرین خرید",
            render: (r) => (r.last_sale_date ? formatDate(r.last_sale_date) : "—"),
          },
          {
            key: "balance",
            header: "بدهی",
            align: "end",
            // Zero is shown as a dash rather than ۰ افغانی: a customer who owes
            // nothing is the normal case and should not read as a figure.
            render: (r) =>
              r.balance ? (
                <span className={r.balance > 0 ? "num font-medium text-amber-700" : "num text-emerald-700"}>
                  {formatMoney(Math.abs(r.balance))}
                  {r.balance < 0 ? " (پیش‌پرداخت)" : ""}
                </span>
              ) : (
                <span className="text-slate-300">—</span>
              ),
          },
        ]}
      />
      {data && data.rows.length === 0 && !q && (
        <EmptyState icon={<Users className="size-10" />} title="هنوز مشتری‌ای ثبت نشده است">
          مشتری را وقتی ثبت کنید که خرید نسیه می‌کند یا مشتری دایمی دکان است.
        </EmptyState>
      )}
      <CustomerForm
        customer={editing}
        open={editing !== undefined}
        onClose={() => setEditing(undefined)}
        onSaved={() => {
          setEditing(undefined);
          reload();
        }}
      />
    </div>
  );
}

/** Add or change a customer. */
export function CustomerForm({
  customer,
  open,
  onClose,
  onSaved,
}: {
  customer: Customer | null | undefined;
  open: boolean;
  onClose: () => void;
  onSaved: (c: Customer) => void;
}) {
  const toast = useToast();
  const [row, setRow] = useState<Customer>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  // Reset whenever the dialog opens, so yesterday's half-typed customer never
  // reappears over today's.
  const [lastOpen, setLastOpen] = useState(false);
  if (open !== lastOpen) {
    setLastOpen(open);
    if (open) {
      setRow(customer ?? { customer_kind: "retail" });
      setErr(null);
    }
  }

  const patch = (v: Partial<Customer>) => setRow((r) => ({ ...r, ...v }));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const saved = await rpc<Customer>("customers.save", { row });
      toast.success(customer?.id ? "مشتری ویرایش شد" : "مشتری ثبت شد");
      onSaved(saved);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const fieldError = (f: string) => (err?.field === f ? err.message : null);

  return (
    <Modal open={open} onClose={onClose} size="lg" title={customer?.id ? "ویرایش مشتری" : "مشتری جدید"}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <div className="grid gap-4 md:grid-cols-2">
          <Field label="نام مشتری" required error={fieldError("full_name")}>
            <Input
              autoFocus
              value={row.full_name ?? ""}
              onChange={(e) => patch({ full_name: e.target.value })}
              invalid={!!fieldError("full_name")}
            />
          </Field>
          <Field label="نام دکان" hint="اگر مشتری دکاندار یا ترمیم‌کار است" error={fieldError("shop_name")}>
            <Input value={row.shop_name ?? ""} onChange={(e) => patch({ shop_name: e.target.value })} />
          </Field>
          <Field label="شماره تماس" error={fieldError("phone")}>
            <Input
              className="ltr"
              value={row.phone ?? ""}
              onChange={(e) => patch({ phone: e.target.value })}
              invalid={!!fieldError("phone")}
            />
          </Field>
          <Field label="شماره دوم" error={fieldError("phone2")}>
            <Input className="ltr" value={row.phone2 ?? ""} onChange={(e) => patch({ phone2: e.target.value })} />
          </Field>
          <Field label="نوع مشتری" hint="قیمتی که در فروش پیشنهاد می‌شود">
            <Select
              value={row.customer_kind ?? "retail"}
              onChange={(e) => patch({ customer_kind: e.target.value })}
            >
              {Object.entries(CUSTOMER_KINDS).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field
            label="سقف قرضه"
            hint="۰ یعنی فقط نقد. از این مبلغ بالاتر هشدار داده می‌شود، اما فروش بسته نمی‌شود."
            error={fieldError("credit_limit")}
          >
            <MoneyInput value={row.credit_limit ?? null} onChange={(v) => patch({ credit_limit: v })} />
          </Field>
          <Field label="آدرس" className="md:col-span-2" error={fieldError("address")}>
            <Input value={row.address ?? ""} onChange={(e) => patch({ address: e.target.value })} />
          </Field>
          <Field label="یادداشت" className="md:col-span-2">
            <Textarea rows={2} value={row.notes ?? ""} onChange={(e) => patch({ notes: e.target.value })} />
          </Field>
        </div>
        <div className="flex justify-end gap-2 border-t border-slate-100 pt-4">
          <Button type="button" onClick={onClose}>
            انصراف
          </Button>
          <Button type="submit" variant="primary" loading={busy} disabled={!row.full_name?.trim()}>
            ذخیره
          </Button>
        </div>
      </form>
    </Modal>
  );
}
