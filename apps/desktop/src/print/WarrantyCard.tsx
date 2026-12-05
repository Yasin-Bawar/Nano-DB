import { CHEMISTRY, ITEM_TYPES } from "../lib/labels";
import { daysUntil, formatDate, formatNumber } from "../lib/format";
import { PrintArea } from "./PrintArea";

/** One printable warranty card (half A4 page). */
export function WarrantyCardBody({ w, customer, item, store }: { w: any; customer: any; item?: any; store: Record<string, string> }) {
  const months = (daysUntil(w.end_date) - daysUntil(w.start_date)) / 30.44;
  return (
    <div className="mb-6 rounded-xl border-2 border-emerald-700 p-5" style={{ breakInside: "avoid" }}>
      <div className="flex items-start justify-between border-b border-emerald-700 pb-3">
        <div className="flex items-center gap-3">
          <img src="/nano-logo.svg" alt="" className="size-12" />
          <div>
            <div className="text-lg font-extrabold">{store.store_name}</div>
            <div className="ltr text-right">{store.store_phone}</div>
          </div>
        </div>
        <div className="text-left">
          <div className="text-xl font-extrabold text-emerald-800">کارت گرانتی</div>
          <div className="ltr text-base font-bold">{w.warranty_no}</div>
        </div>
      </div>
      <table className="mt-3 w-full">
        <tbody>
          <tr><td className="w-28 py-1 font-bold">نام مشتری:</td><td>{customer?.full_name}</td><td className="w-24 font-bold">تلفن:</td><td className="ltr text-right">{customer?.phone}</td></tr>
          <tr><td className="py-1 font-bold">جنس:</td><td colSpan={3} className="latin-digits">{ITEM_TYPES[w.item_type]} — {w.description}</td></tr>
          <tr><td className="py-1 font-bold">شماره سریال:</td><td className="ltr text-right font-bold">{w.serial}</td>
            {item ? <>
              <td className="font-bold">مشخصات:</td>
              <td className="latin-digits">{w.item_type === "battery" ? `${CHEMISTRY[item.chemistry] ?? ""} ${item.voltage ?? ""}V ${item.capacity_ah ?? ""}Ah` : `${item.brand} ${item.model}${item.motor_serial ? ` / موتور ${item.motor_serial}` : ""}`}</td>
            </> : <td colSpan={2} />}
          </tr>
          <tr><td className="py-1 font-bold">شروع گرانتی:</td><td>{formatDate(w.start_date)}</td><td className="font-bold">ختم گرانتی:</td><td className="font-bold">{formatDate(w.end_date)}</td></tr>
          <tr><td className="py-1 font-bold">مدت:</td><td>{formatNumber(Math.round(months))} ماه</td><td className="font-bold">فاکتور:</td><td className="ltr text-right">{w.invoice_no ?? "—"}</td></tr>
        </tbody>
      </table>
      {w.terms && <div className="mt-3 rounded bg-gray-50 p-2 text-[11px] leading-5"><b>شرایط گرانتی: </b>{w.terms}</div>}
      <div className="mt-8 flex justify-between">
        <div className="w-40 border-t border-black pt-1 text-center text-[11px]">مهر و امضای فروشگاه</div>
        <div className="w-40 border-t border-black pt-1 text-center text-[11px]">امضای مشتری</div>
      </div>
    </div>
  );
}

export function WarrantyCardsPrint({ cards }: { cards: { w: any; customer: any; item?: any; store: Record<string, string> }[] }) {
  return (
    <PrintArea>
      {cards.map((c) => <WarrantyCardBody key={c.w.id} {...c} />)}
    </PrintArea>
  );
}
