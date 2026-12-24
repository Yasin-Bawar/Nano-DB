import { Link, useParams } from "react-router-dom";
import { ArrowRight, Printer } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { faDigits, formatDate, formatDateTime, formatMoney } from "../lib/format";
import { DOC_KINDS, UNITS } from "../lib/labels";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { printNow } from "../print/PrintArea";
import DispatchNote from "../print/DispatchNote";

/**
 * One stock document: what moved, where from, where to, and who took it.
 *
 * The slip can be reprinted at any time — the signed paper copy is the shop's
 * half of the record, so losing it must not mean losing the ability to produce
 * another.
 */
export default function StockDocPage() {
  const { id = "" } = useParams();
  const { data, loading, error } = useRpc<{ doc: any; lines: any[] }>("stock.doc", { id });
  const store = useRpc<Record<string, string>>("settings.get");

  if (loading && !data) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const { doc, lines } = data;

  const totalQty = lines.reduce((s, l) => s + (l.qty ?? 0), 0);
  const totalValue = lines.reduce((s, l) => s + (l.unit_cost ?? 0) * (l.qty ?? 0), 0);
  const priced = lines.some((l) => l.unit_cost);

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <StatusBadge map={DOC_KINDS} value={doc.kind} />
            <span className="ltr">{doc.doc_no}</span>
          </span>
        }
        subtitle={
          <Link to="/movements" className="flex items-center gap-1 text-brand-700 hover:underline">
            <ArrowRight className="size-3.5" />
            حرکات انبار
          </Link>
        }
        actions={
          <Button variant="primary" icon={<Printer className="size-4" />} onClick={printNow}>
            چاپ برگه
          </Button>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="مشخصات سند">
          <InfoRow label="تاریخ">{formatDate(doc.doc_date)}</InfoRow>
          {doc.worker_name && <InfoRow label="تحویل‌گیرنده">{doc.worker_name}</InfoRow>}
          {doc.supplier_name && <InfoRow label="تأمین‌کننده">{doc.supplier_name}</InfoRow>}
          <InfoRow label="از">{doc.from_name ?? "—"}</InfoRow>
          <InfoRow label="به">{doc.to_name ?? "—"}</InfoRow>
          <InfoRow label="تعداد کل">
            <span className="num font-semibold">{faDigits(totalQty)}</span>
          </InfoRow>
          {priced && <InfoRow label="ارزش">{formatMoney(totalValue)}</InfoRow>}
          {doc.note && <p className="mt-3 whitespace-pre-line text-sm leading-7 text-slate-600">{doc.note}</p>}
          <p className="mt-3 text-xs text-slate-400">ثبت شده در {formatDateTime(doc.created_at)}</p>
        </Card>

        <Card title="قطعات" className="lg:col-span-2" padded={false}>
          <table className="w-full text-sm">
            <thead className="bg-slate-50 text-xs text-slate-500">
              <tr>
                <th className="px-4 py-2 text-start font-medium">قطعه</th>
                <th className="px-4 py-2 text-start font-medium">کود پرزه</th>
                <th className="px-4 py-2 text-start font-medium">محل</th>
                <th className="px-4 py-2 text-end font-medium">تعداد</th>
                {priced && <th className="px-4 py-2 text-end font-medium">قیمت واحد</th>}
              </tr>
            </thead>
            <tbody>
              {lines.map((l) => (
                <tr key={l.part_id} className="border-t border-slate-100">
                  <td className="px-4 py-2">
                    <Link to={`/parts/${l.part_id}`} className="font-medium text-brand-700 hover:underline">
                      {l.part_name}
                    </Link>
                    {l.name_en && <div className="ltr text-xs text-slate-400">{l.name_en}</div>}
                  </td>
                  <td className="ltr px-4 py-2 text-xs">{l.sku ?? "—"}</td>
                  <td className="ltr px-4 py-2 text-xs">{l.storage_location ?? "—"}</td>
                  <td className="num px-4 py-2 text-end font-semibold">
                    {faDigits(l.qty)} <span className="text-xs font-normal text-slate-400">{UNITS[l.unit] ?? ""}</span>
                  </td>
                  {priced && <td className="px-4 py-2 text-end">{l.unit_cost ? formatMoney(l.unit_cost) : "—"}</td>}
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      </div>

      {store.data && <DispatchNote doc={doc} lines={lines} store={store.data} />}
    </div>
  );
}
