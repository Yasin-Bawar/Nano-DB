import { useState } from "react";
import { useParams } from "react-router-dom";
import { ArrowRight, HandCoins, Pencil, Printer } from "lucide-react";
import { Link } from "react-router-dom";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { CUSTOMER_KINDS, PAYMENT_METHODS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { Badge, Button, Card, ErrorBox, InfoRow, PageHeader, Spinner } from "../components/ui";
import { CustomerForm, type Customer } from "./CustomersPage";
import PaymentForm from "./PaymentForm";

interface StatementRow {
  kind: string;
  id: string;
  doc_no: string;
  date: string;
  charge: number;
  credit: number;
  method?: string | null;
  note?: string | null;
  balance: number;
}

interface Statement {
  customer: Customer;
  rows: StatementRow[];
  balance: number;
  credit_limit: number;
  over_credit_limit: boolean;
}

/**
 * One customer's account, as a passbook: every sale and every payment in date
 * order with the balance after each.
 *
 * The balance is computed from those rows, never stored, so the number at the
 * top and the list underneath it cannot disagree.
 */
export default function CustomerDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const [editing, setEditing] = useState(false);
  const [paying, setPaying] = useState(false);
  const { data, loading, error, reload } = useRpc<Statement>("accounts.customer", { id }, !!id);

  if (loading) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const c = data.customer;

  return (
    <div>
      <Link to="/customers" className="mb-3 inline-flex items-center gap-1 text-sm text-slate-500 hover:text-brand-700">
        <ArrowRight className="size-4" />
        بازگشت به مشتریان
      </Link>
      <PageHeader
        title={c.full_name ?? ""}
        subtitle={c.shop_name ?? undefined}
        actions={
          <>
            {can("payments.edit") && (
              <Button variant="primary" icon={<HandCoins className="size-4" />} onClick={() => setPaying(true)}>
                دریافت پول
              </Button>
            )}
            {can("customers.edit") && (
              <Button icon={<Pencil className="size-4" />} onClick={() => setEditing(true)}>
                ویرایش
              </Button>
            )}
            <Button icon={<Printer className="size-4" />} onClick={() => window.print()}>
              چاپ
            </Button>
          </>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card className="lg:col-span-1">
          <InfoRow label="کد">{c.code ?? "—"}</InfoRow>
          <InfoRow label="تماس">
            <span className="ltr">{c.phone ?? "—"}</span>
          </InfoRow>
          {c.phone2 && (
            <InfoRow label="شماره دوم">
              <span className="ltr">{c.phone2}</span>
            </InfoRow>
          )}
          <InfoRow label="نوع">{CUSTOMER_KINDS[c.customer_kind ?? "retail"] ?? "پرچون"}</InfoRow>
          <InfoRow label="سقف قرضه">{data.credit_limit ? formatMoney(data.credit_limit) : "فقط نقد"}</InfoRow>
          {c.address && <InfoRow label="آدرس">{c.address}</InfoRow>}
          {c.notes && <InfoRow label="یادداشت">{c.notes}</InfoRow>}
        </Card>

        <Card className="lg:col-span-2">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div>
              <div className="text-sm text-slate-500">مانده حساب</div>
              <div
                className={
                  data.balance > 0
                    ? "num text-3xl font-bold text-amber-700"
                    : data.balance < 0
                      ? "num text-3xl font-bold text-emerald-700"
                      : "num text-3xl font-bold text-slate-700"
                }
              >
                {formatMoney(Math.abs(data.balance))}
              </div>
              <div className="mt-1 text-xs text-slate-500">
                {data.balance > 0
                  ? "این مبلغ را مشتری به دکان بدهکار است"
                  : data.balance < 0
                    ? "این مبلغ نزد دکان امانت است"
                    : "حساب صاف است"}
              </div>
            </div>
            {data.over_credit_limit && (
              <Badge tone="red">از سقف قرضه عبور کرده است</Badge>
            )}
          </div>
        </Card>
      </div>

      <h2 className="mt-6 mb-3 text-lg font-bold">گردش حساب</h2>
      <DataTable
        rows={data.rows}
        empty="هنوز خرید یا پرداختی ثبت نشده است"
        rowKey={(r) => `${r.kind}-${r.id}`}
        columns={[
          { key: "date", header: "تاریخ", render: (r) => formatDate(r.date) },
          {
            key: "kind",
            header: "شرح",
            render: (r) => (
              <div>
                <div className="font-medium">{r.kind === "sale" ? "فروش پرزه" : "پرداخت"}</div>
                <div className="ltr text-xs text-slate-400">{r.doc_no}</div>
                {r.note && <div className="text-xs text-slate-500">{r.note}</div>}
              </div>
            ),
          },
          {
            key: "method",
            header: "روش",
            render: (r) => (r.method ? (PAYMENT_METHODS[r.method] ?? r.method) : "—"),
          },
          {
            key: "charge",
            header: "بدهکار",
            align: "end",
            render: (r) => (r.charge ? <span className="num">{formatMoney(r.charge)}</span> : <span className="text-slate-300">—</span>),
          },
          {
            key: "credit",
            header: "بستانکار",
            align: "end",
            render: (r) => (r.credit ? <span className="num text-emerald-700">{formatMoney(r.credit)}</span> : <span className="text-slate-300">—</span>),
          },
          {
            key: "balance",
            header: "مانده",
            align: "end",
            render: (r) => <span className="num font-medium">{formatMoney(r.balance)}</span>,
          },
        ]}
        footer={
          <tr className="border-t-2 border-slate-200 bg-slate-50 font-bold">
            <td className="px-3 py-2" colSpan={5}>
              مانده نهایی ({faDigits(data.rows.length)} قلم)
            </td>
            <td className="num px-3 py-2 text-end">{formatMoney(data.balance)}</td>
          </tr>
        }
      />

      <CustomerForm
        customer={editing ? c : undefined}
        open={editing}
        onClose={() => setEditing(false)}
        onSaved={() => {
          setEditing(false);
          reload();
        }}
      />
      <PaymentForm
        open={paying}
        direction="in"
        party={c.id ? { kind: "customer", id: c.id, name: c.full_name ?? "", balance: data.balance } : null}
        onClose={() => setPaying(false)}
        onSaved={() => {
          setPaying(false);
          reload();
        }}
      />
    </div>
  );
}
