import { useState } from "react";
import { Link, useParams } from "react-router-dom";
import { ArrowRight, Download, Pencil } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { PURCHASE_STATUS, UNITS } from "../lib/labels";
import { useToast } from "../components/Toast";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { PurchaseForm, ReceiveModal } from "./PurchasesPage";

export default function PurchaseDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [receiving, setReceiving] = useState(false);
  const { data, loading, error, reload } = useRpc<{ purchase: any; items: any[]; receipts: any[] }>("purchases.get", { id });

  if (loading && !data) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const { purchase: pu, items, receipts } = data;

  const ordered = items.reduce((s, i) => s + i.qty_ordered, 0);
  const received = items.reduce((s, i) => s + i.qty_received, 0);
  const total = items.reduce((s, i) => s + (i.unit_cost ?? 0) * i.qty_ordered, 0);
  const outstanding = ordered - received;

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <StatusBadge map={PURCHASE_STATUS} value={pu.status} />
            <span className="ltr">{pu.doc_no}</span>
          </span>
        }
        subtitle={
          <Link to="/purchases" className="flex items-center gap-1 text-brand-700 hover:underline">
            <ArrowRight className="size-3.5" />
            خرید و رسید
          </Link>
        }
        actions={
          can("purchasing.edit") && (
            <>
              {outstanding > 0 && (
                <Button variant="primary" icon={<Download className="size-4" />} onClick={() => setReceiving(true)}>
                  ثبت رسید جنس
                </Button>
              )}
              <Button icon={<Pencil className="size-4" />} onClick={() => setEditing(true)}>
                ویرایش
              </Button>
            </>
          )
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="مشخصات خرید">
          <InfoRow label="تأمین‌کننده">{pu.supplier_name ?? "—"}</InfoRow>
          {pu.supplier_phone && (
            <InfoRow label="تماس">
              <span className="ltr">{pu.supplier_phone}</span>
            </InfoRow>
          )}
          <InfoRow label="تاریخ">{formatDate(pu.purchase_date)}</InfoRow>
          {pu.supplier_ref && (
            <InfoRow label="مرجع">
              <span className="ltr">{pu.supplier_ref}</span>
            </InfoRow>
          )}
          <InfoRow label="سفارش / رسیده">
            <span className="num">
              {faDigits(ordered)} / {faDigits(received)}
            </span>
          </InfoRow>
          <InfoRow label="ارزش سفارش">{formatMoney(total)}</InfoRow>
          {pu.notes && <p className="mt-3 whitespace-pre-line text-sm leading-7 text-slate-600">{pu.notes}</p>}
        </Card>

        <Card title="اقلام" className="lg:col-span-2" padded={false}>
          <table className="w-full text-sm">
            <thead className="bg-slate-50 text-xs text-slate-500">
              <tr>
                <th className="px-4 py-2 text-start font-medium">قطعه</th>
                <th className="px-4 py-2 text-end font-medium">سفارش</th>
                <th className="px-4 py-2 text-end font-medium">رسیده</th>
                <th className="px-4 py-2 text-end font-medium">باقی</th>
                <th className="px-4 py-2 text-end font-medium">قیمت واحد</th>
              </tr>
            </thead>
            <tbody>
              {items.map((i) => {
                const left = i.qty_ordered - i.qty_received;
                return (
                  <tr key={i.id} className="border-t border-slate-100">
                    <td className="px-4 py-2">
                      <Link to={`/parts/${i.part_id}`} className="font-medium text-brand-700 hover:underline">
                        {i.part_name}
                      </Link>
                      <div className="ltr text-xs text-slate-400">{i.sku ?? ""}</div>
                    </td>
                    <td className="num px-4 py-2 text-end">
                      {faDigits(i.qty_ordered)} <span className="text-xs text-slate-400">{UNITS[i.unit] ?? ""}</span>
                    </td>
                    <td className="num px-4 py-2 text-end">{faDigits(i.qty_received)}</td>
                    <td className={left > 0 ? "num px-4 py-2 text-end font-semibold text-amber-700" : "num px-4 py-2 text-end text-slate-400"}>
                      {faDigits(left)}
                    </td>
                    <td className="px-4 py-2 text-end">{i.unit_cost ? formatMoney(i.unit_cost) : "—"}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </Card>

        <Card title="رسیدهای این خرید" className="lg:col-span-3">
          {receipts.length === 0 ? (
            <p className="text-sm text-slate-500">
              هنوز چیزی از این خرید نرسیده است. وقتی جنس رسید، با «ثبت رسید جنس» تعداد رسیده را وارد کنید تا موجودی انبار
              زیاد شود.
            </p>
          ) : (
            <ul className="divide-y divide-slate-100">
              {receipts.map((r) => (
                <li key={r.id} className="flex items-center gap-3 py-2 text-sm">
                  <Link to={`/movements/${r.id}`} className="ltr font-medium text-brand-700 hover:underline">
                    {r.doc_no}
                  </Link>
                  <span className="text-slate-500">{formatDate(r.doc_date)}</span>
                  <span className="text-xs text-slate-500">{r.note ?? ""}</span>
                  <span className="num ms-auto font-semibold">{faDigits(r.qty)}</span>
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>

      <PurchaseForm
        open={editing}
        purchase={{ ...pu, items }}
        onClose={() => setEditing(false)}
        onSaved={() => {
          setEditing(false);
          reload();
          toast.success("خرید ذخیره شد");
        }}
      />
      <ReceiveModal
        open={receiving}
        purchaseId={id}
        items={items}
        onClose={() => setReceiving(false)}
        onSaved={() => {
          setReceiving(false);
          reload();
          toast.success("رسید ثبت شد و موجودی انبار زیاد شد");
        }}
      />
    </div>
  );
}
