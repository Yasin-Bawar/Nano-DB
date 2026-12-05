import { formatDate, formatMoney, formatNumber } from "../lib/format";
import { ITEM_TYPES, PAYMENT_METHODS } from "../lib/labels";
import { PrintArea, PrintHeader } from "./PrintArea";

export function InvoicePrint({ data }: { data: any }) {
  const { sale, items, customer, payments, store, paid, balance } = data;
  const valid = payments.filter((p: any) => p.status === "valid");
  return (
    <PrintArea>
      <div className="print-page">
        <PrintHeader store={store} title={sale.status === "voided" ? "فاکتور فروش (باطل شده)" : "فاکتور فروش"} number={sale.invoice_no} date={formatDate(sale.sale_date)} />
        <table className="mb-4 w-full">
          <tbody>
            <tr><td className="py-0.5 font-bold">مشتری:</td><td>{customer?.full_name}{customer?.father_name ? ` فرزند ${customer.father_name}` : ""}</td><td className="font-bold">تلفن:</td><td className="ltr text-right">{customer?.phone}</td></tr>
            <tr><td className="py-0.5 font-bold">آدرس:</td><td>{customer?.address ?? "—"}</td><td className="font-bold">فروشنده:</td><td>{sale.seller_name ?? "—"}</td></tr>
          </tbody>
        </table>
        <table className="w-full border-collapse">
          <thead>
            <tr className="bg-gray-100">
              {["#", "شرح", "نوع", "سریال", "تعداد", "قیمت واحد", "تخفیف", "جمع"].map((h) => <th key={h} className="border border-gray-400 px-2 py-1 text-right">{h}</th>)}
            </tr>
          </thead>
          <tbody>
            {items.map((it: any, i: number) => (
              <tr key={it.id}>
                <td className="border border-gray-400 px-2 py-1">{formatNumber(i + 1)}</td>
                <td className="latin-digits border border-gray-400 px-2 py-1">{it.description}{it.battery_serial ? ` (بتری: ${it.battery_serial})` : ""}</td>
                <td className="border border-gray-400 px-2 py-1">{ITEM_TYPES[it.item_type]}</td>
                <td className="border border-gray-400 px-2 py-1 ltr text-right">{it.serial ?? ""}</td>
                <td className="border border-gray-400 px-2 py-1">{formatNumber(it.quantity)}</td>
                <td className="border border-gray-400 px-2 py-1">{formatMoney(it.unit_price)}</td>
                <td className="border border-gray-400 px-2 py-1">{it.discount ? formatMoney(it.discount) : "—"}</td>
                <td className="border border-gray-400 px-2 py-1 font-bold">{formatMoney(it.line_total)}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <div className="mt-3 flex justify-between gap-6">
          <div className="flex-1">
            {valid.length > 0 && (
              <>
                <div className="mb-1 font-bold">پرداخت‌ها</div>
                {valid.map((p: any) => <div key={p.id}>{formatDate(p.payment_date)} — {PAYMENT_METHODS[p.method]} — {formatMoney(p.amount)} <span className="ltr">({p.receipt_no})</span></div>)}
              </>
            )}
            {sale.notes && <div className="mt-2">یادداشت: {sale.notes}</div>}
          </div>
          <table className="w-64">
            <tbody>
              <tr><td className="py-0.5">جمع:</td><td className="text-left">{formatMoney(sale.subtotal)}</td></tr>
              <tr><td className="py-0.5">تخفیف:</td><td className="text-left">{formatMoney(sale.discount)}</td></tr>
              <tr className="border-t border-black text-base font-bold"><td className="py-1">مجموع:</td><td className="text-left">{formatMoney(sale.total)}</td></tr>
              <tr><td className="py-0.5">پرداخت شده:</td><td className="text-left">{formatMoney(paid)}</td></tr>
              <tr className="font-bold"><td className="py-0.5">باقی‌مانده:</td><td className="text-left">{formatMoney(balance)}</td></tr>
            </tbody>
          </table>
        </div>
        <div className="mt-12 flex justify-between">
          <div className="w-48 border-t border-black pt-1 text-center">امضای فروشنده</div>
          <div className="w-48 border-t border-black pt-1 text-center">امضای خریدار</div>
        </div>
        {store.invoice_footer && <div className="mt-6 border-t border-gray-300 pt-2 text-center text-[11px]">{store.invoice_footer}</div>}
      </div>
    </PrintArea>
  );
}
