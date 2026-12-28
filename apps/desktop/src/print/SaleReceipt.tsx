import { faDigits, formatDate, formatMoney } from "../lib/format";
import { PAYMENT_METHODS, UNITS } from "../lib/labels";
import { PrintArea, PrintHeader } from "./PrintArea";

/**
 * The slip the customer leaves with.
 *
 * Shows the prices that were actually charged, which is why the sale stores
 * its own figures rather than recomputing from the catalog: a receipt
 * reprinted a year later must still say what was paid.
 */
export default function SaleReceipt({
  sale,
  lines,
  store,
  owed = 0,
}: {
  sale: Record<string, any>;
  lines: Record<string, any>[];
  store: Record<string, string>;
  /** What is still owed after this sale, for a credit sale. */
  owed?: number;
}) {
  const gross = lines.reduce((s, l) => s + (l.unit_price ?? 0) * (l.qty ?? 0), 0);
  const discount = sale.discount ?? 0;
  const paid = sale.paid ?? sale.total ?? 0;

  return (
    <PrintArea>
      <PrintHeader store={store} title="رسید فروش پرزه" number={sale.doc_no ?? ""} date={formatDate(sale.sale_date)} />

      {(sale.customer_name || sale.customer_phone) && (
        <table className="mb-4 w-full">
          <tbody>
            {sale.customer_name && (
              <tr>
                <td className="w-24 py-0.5 align-top font-bold">مشتری</td>
                <td className="py-0.5">{sale.customer_name}</td>
              </tr>
            )}
            {sale.customer_phone && (
              <tr>
                <td className="w-24 py-0.5 align-top font-bold">تماس</td>
                <td className="ltr py-0.5 text-right">{sale.customer_phone}</td>
              </tr>
            )}
          </tbody>
        </table>
      )}

      <table className="w-full border-collapse">
        <thead>
          <tr className="border-y border-black">
            <th className="w-8 py-1 text-right">#</th>
            <th className="py-1 text-right">پرزه</th>
            <th className="w-24 py-1 text-right">کود</th>
            <th className="w-16 py-1 text-right">تعداد</th>
            <th className="w-24 py-1 text-right">فی</th>
            <th className="w-28 py-1 text-right">مبلغ</th>
          </tr>
        </thead>
        <tbody>
          {lines.map((l, i) => (
            <tr key={l.id ?? i} className="border-b border-slate-300">
              <td className="py-1 align-top">{faDigits(i + 1)}</td>
              <td className="py-1 align-top">
                {l.part_name}
                {l.name_en && <span className="ltr block text-[10px]">{l.name_en}</span>}
              </td>
              <td className="ltr py-1 align-top">{l.sku ?? "—"}</td>
              <td className="py-1 align-top">
                {faDigits(l.qty)} {UNITS[l.unit] ?? ""}
              </td>
              <td className="py-1 align-top">{formatMoney(l.unit_price)}</td>
              <td className="py-1 align-top">{formatMoney((l.unit_price ?? 0) * (l.qty ?? 0))}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          {discount > 0 && (
            <>
              <tr>
                <td className="py-1" colSpan={5}>
                  جمع
                </td>
                <td className="py-1">{formatMoney(gross)}</td>
              </tr>
              <tr>
                <td className="py-1" colSpan={5}>
                  تخفیف
                </td>
                <td className="py-1">− {formatMoney(discount)}</td>
              </tr>
            </>
          )}
          <tr className="border-t border-black text-base font-bold">
            <td className="py-1.5" colSpan={5}>
              قابل پرداخت
            </td>
            <td className="py-1.5">{formatMoney(sale.total)}</td>
          </tr>
          {/* Printed only when something is left owing: a cash customer does
              not need two more lines telling him he paid. */}
          {owed > 0 && (
            <>
              <tr>
                <td className="py-1" colSpan={5}>
                  دریافت شد ({PAYMENT_METHODS[sale.payment_method ?? "cash"] ?? "نقد"})
                </td>
                <td className="py-1">{formatMoney(paid)}</td>
              </tr>
              <tr className="text-base font-bold">
                <td className="py-1.5" colSpan={5}>
                  باقی‌مانده (نسیه)
                </td>
                <td className="py-1.5">{formatMoney(owed)}</td>
              </tr>
            </>
          )}
        </tfoot>
      </table>

      {sale.note && <p className="mt-4">{sale.note}</p>}
      <p className="mt-6 text-[11px]">
        فروشنده: {sale.sold_by_name ?? "—"}
      </p>
      <p className="mt-6">از خرید شما سپاسگزاریم.</p>
    </PrintArea>
  );
}
