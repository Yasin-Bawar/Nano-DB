import { formatDate, formatMoney } from "../lib/format";
import { SERVICE_STATUS } from "../lib/labels";
import { PrintArea, PrintHeader } from "./PrintArea";

export function ServiceReceiptPrint({ data }: { data: any }) {
  const { order: o, customer, bicycle, battery, warranty, store } = data;
  return (
    <PrintArea>
      <PrintHeader store={store} title="رسید سرویس و ترمیم" number={o.order_no} date={formatDate(o.received_date)} />
      <table className="mb-4 w-full">
        <tbody>
          <tr><td className="w-32 py-1 font-bold">مشتری:</td><td>{customer?.full_name}</td><td className="w-24 font-bold">تلفن:</td><td className="ltr text-right">{customer?.phone}</td></tr>
          <tr><td className="py-1 font-bold">جنس:</td><td colSpan={3}>
            {bicycle ? `بایسکل ${bicycle.brand} ${bicycle.model} — شاسی ${bicycle.frame_serial}` : ""}
            {battery ? ` بتری ${battery.brand} — سریال ${battery.serial}` : ""}
            {!bicycle && !battery ? o.item_description ?? "—" : ""}
          </td></tr>
          <tr><td className="py-1 font-bold">ادعای گرانتی:</td><td>{o.is_warranty_claim ? `بلی (${warranty?.warranty_no ?? ""})` : "خیر"}</td><td className="font-bold">وضعیت:</td><td>{SERVICE_STATUS[o.status]?.label}</td></tr>
          <tr><td className="py-1 font-bold">تاریخ وعده:</td><td>{formatDate(o.promised_date)}</td><td className="font-bold">تحویل:</td><td>{formatDate(o.delivered_date)}</td></tr>
        </tbody>
      </table>
      <div className="mb-2"><b>شرح مشکل: </b>{o.problem}</div>
      {o.diagnosis && <div className="mb-2"><b>تشخیص: </b>{o.diagnosis}</div>}
      {o.work_done && <div className="mb-2"><b>کار انجام شده: </b>{o.work_done}</div>}
      <table className="mt-4 w-64">
        <tbody>
          <tr><td>اجرت:</td><td className="text-left">{formatMoney(o.labor_cost)}</td></tr>
          <tr><td>پرزه‌جات:</td><td className="text-left">{formatMoney(o.parts_cost)}</td></tr>
          <tr className="border-t border-black font-bold"><td>مجموع:</td><td className="text-left">{formatMoney(o.total)}</td></tr>
        </tbody>
      </table>
      <div className="mt-12 flex justify-between">
        <div className="w-48 border-t border-black pt-1 text-center">امضای تخنیکار</div>
        <div className="w-48 border-t border-black pt-1 text-center">امضای مشتری</div>
      </div>
    </PrintArea>
  );
}
