import { faDigits, formatDate, formatMoney } from "../lib/format";
import { DOC_KINDS, UNITS } from "../lib/labels";
import { PrintArea, PrintHeader } from "./PrintArea";

/**
 * The slip the shop worker signs when he carries parts away.
 *
 * It is the paper half of the record: the store keeper keeps a signed copy, so
 * a disagreement about what left the store house can be settled without
 * anyone's memory. The same layout prints every kind of stock document, since
 * all of them may need to go in a file.
 */
export default function DispatchNote({
  doc,
  lines,
  store,
}: {
  doc: Record<string, any>;
  lines: Record<string, any>[];
  store: Record<string, string>;
}) {
  const totalQty = lines.reduce((s, l) => s + (l.qty ?? 0), 0);
  const totalValue = lines.reduce((s, l) => s + (l.unit_cost ?? 0) * (l.qty ?? 0), 0);
  const priced = lines.some((l) => l.unit_cost);

  return (
    <PrintArea>
      <PrintHeader
        store={store}
        title={DOC_KINDS[doc.kind]?.label ?? "سند انبار"}
        number={doc.doc_no ?? ""}
        date={formatDate(doc.doc_date)}
      />

      <table className="mb-4 w-full">
        <tbody>
          {doc.worker_name && (
            <tr>
              <td className="w-28 py-0.5 align-top font-bold">تحویل‌گیرنده</td>
              <td className="py-0.5">{doc.worker_name}</td>
            </tr>
          )}
          {doc.supplier_name && (
            <tr>
              <td className="w-28 py-0.5 align-top font-bold">تأمین‌کننده</td>
              <td className="py-0.5">{doc.supplier_name}</td>
            </tr>
          )}
          <tr>
            <td className="w-28 py-0.5 align-top font-bold">از</td>
            <td className="py-0.5">{doc.from_name ?? "—"}</td>
          </tr>
          <tr>
            <td className="w-28 py-0.5 align-top font-bold">به</td>
            <td className="py-0.5">{doc.to_name ?? "—"}</td>
          </tr>
          {doc.note && (
            <tr>
              <td className="w-28 py-0.5 align-top font-bold">یادداشت</td>
              <td className="py-0.5">{doc.note}</td>
            </tr>
          )}
        </tbody>
      </table>

      <table className="w-full border-collapse">
        <thead>
          <tr className="border-y border-black">
            <th className="w-8 py-1 text-right">#</th>
            <th className="py-1 text-right">قطعه</th>
            <th className="w-28 py-1 text-right">کود پرزه</th>
            <th className="w-20 py-1 text-right">محل</th>
            <th className="w-20 py-1 text-right">تعداد</th>
            {priced && <th className="w-28 py-1 text-right">قیمت واحد</th>}
          </tr>
        </thead>
        <tbody>
          {lines.map((l, i) => (
            <tr key={l.part_id} className="border-b border-slate-300">
              <td className="py-1 align-top">{faDigits(i + 1)}</td>
              <td className="py-1 align-top">
                {l.part_name}
                {l.name_en && <span className="ltr block text-[10px]">{l.name_en}</span>}
              </td>
              <td className="ltr py-1 align-top">{l.sku ?? "—"}</td>
              <td className="ltr py-1 align-top">{l.storage_location ?? "—"}</td>
              <td className="py-1 align-top">
                {faDigits(l.qty)} {UNITS[l.unit] ?? ""}
              </td>
              {priced && <td className="py-1 align-top">{l.unit_cost ? formatMoney(l.unit_cost) : "—"}</td>}
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr className="border-t border-black font-bold">
            <td className="py-1" colSpan={4}>
              جمع
            </td>
            <td className="py-1">{faDigits(totalQty)}</td>
            {priced && <td className="py-1">{formatMoney(totalValue)}</td>}
          </tr>
        </tfoot>
      </table>

      {store.dispatch_note_footer && <p className="mt-6">{store.dispatch_note_footer}</p>}

      <div className="mt-10 flex justify-between">
        <div className="w-56">
          <div className="border-b border-black pb-10" />
          <div className="pt-1 text-center">امضای تحویل‌دهنده (انباردار)</div>
        </div>
        <div className="w-56">
          <div className="border-b border-black pb-10" />
          <div className="pt-1 text-center">امضای تحویل‌گیرنده</div>
        </div>
      </div>
    </PrintArea>
  );
}
