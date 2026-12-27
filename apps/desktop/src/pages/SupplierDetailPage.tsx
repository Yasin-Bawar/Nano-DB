import { useState } from "react";
import { Link, useParams } from "react-router-dom";
import { ArrowRight, Printer, Wallet } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { PAYMENT_METHODS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner } from "../components/ui";
import PaymentForm from "./PaymentForm";

interface Row {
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

/**
 * One supplier's account.
 *
 * The debt is taken from what **arrived**, not from what was ordered: a
 * purchase order is an intention, and goods on the shelf are a debt. A partly
 * delivered order therefore shows only the part that came.
 */
export default function SupplierDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const [paying, setPaying] = useState(false);
  const { data, loading, error, reload } = useRpc<{ supplier: any; rows: Row[]; balance: number }>(
    "accounts.supplier",
    { id },
    !!id,
  );

  if (loading) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const s = data.supplier;

  return (
    <div>
      <Link to="/suppliers" className="mb-3 inline-flex items-center gap-1 text-sm text-slate-500 hover:text-brand-700">
        <ArrowRight className="size-4" />
        بازگشت به تأمین‌کنندگان
      </Link>
      <PageHeader
        title={s.name}
        actions={
          <>
            {can("payments.edit") && (
              <Button variant="primary" icon={<Wallet className="size-4" />} onClick={() => setPaying(true)}>
                پرداخت
              </Button>
            )}
            <Button icon={<Printer className="size-4" />} onClick={() => window.print()}>
              چاپ
            </Button>
          </>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card>
          <InfoRow label="تماس">
            <span className="ltr">{s.phone ?? "—"}</span>
          </InfoRow>
          {s.address && <InfoRow label="آدرس">{s.address}</InfoRow>}
          {s.notes && <InfoRow label="یادداشت">{s.notes}</InfoRow>}
        </Card>
        <Card className="lg:col-span-2">
          <div className="text-sm text-slate-500">مانده حساب</div>
          <div
            className={
              data.balance > 0 ? "num text-3xl font-bold text-amber-700" : "num text-3xl font-bold text-slate-700"
            }
          >
            {formatMoney(Math.abs(data.balance))}
          </div>
          <div className="mt-1 text-xs text-slate-500">
            {data.balance > 0
              ? "این مبلغ را دکان به تأمین‌کننده قرض‌دار است"
              : data.balance < 0
                ? "این مبلغ نزد تأمین‌کننده پیش‌پرداخت است"
                : "حساب صاف است"}
          </div>
        </Card>
      </div>

      <h2 className="mt-6 mb-3 text-lg font-bold">گردش حساب</h2>
      <DataTable
        rows={data.rows}
        rowKey={(r) => `${r.kind}-${r.id}`}
        empty="هنوز خرید یا پرداختی ثبت نشده است"
        columns={[
          { key: "date", header: "تاریخ", render: (r) => formatDate(r.date) },
          {
            key: "kind",
            header: "شرح",
            render: (r) => (
              <div>
                <div className="font-medium">{r.kind === "purchase" ? "خرید (رسید شده)" : "پرداخت"}</div>
                <div className="ltr text-xs text-slate-400">{r.doc_no}</div>
                {r.note && <div className="text-xs text-slate-500">{r.note}</div>}
              </div>
            ),
          },
          { key: "method", header: "روش", render: (r) => (r.method ? (PAYMENT_METHODS[r.method] ?? r.method) : "—") },
          {
            key: "charge",
            header: "بدهکار",
            align: "end",
            render: (r) => (r.charge ? <span className="num">{formatMoney(r.charge)}</span> : <span className="text-slate-300">—</span>),
          },
          {
            key: "credit",
            header: "پرداخت شده",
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

      <PaymentForm
        open={paying}
        direction="out"
        party={s.id ? { kind: "supplier", id: s.id, name: s.name, balance: data.balance } : null}
        onClose={() => setPaying(false)}
        onSaved={() => {
          setPaying(false);
          reload();
        }}
      />
    </div>
  );
}
