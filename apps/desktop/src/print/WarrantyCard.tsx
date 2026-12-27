import { CHEMISTRY } from "../lib/labels";
import { formatDate, formatNumber } from "../lib/format";
import { PrintArea } from "./PrintArea";

/**
 * The guarantee card handed over with the machine. It covers the battery — the
 * motorcycle itself carries no warranty — and is laid out as the same ruled
 * grid as the invoice so the two read as one set of papers.
 */
export function WarrantyCardBody({ invoice, owner, store }: { invoice: any; owner: any; store: Record<string, string> }) {
  const cell = "border border-black px-2 py-[3px] align-top";
  const head = `${cell} w-[20%] bg-gray-50 text-right font-bold`;
  const spec =
    [
      invoice.bat_chemistry && CHEMISTRY[invoice.bat_chemistry],
      invoice.bat_voltage && `${invoice.bat_voltage}V`,
      invoice.bat_capacity_ah && `${invoice.bat_capacity_ah}Ah`,
    ]
      .filter(Boolean)
      .join(" ") || "—";

  return (
    <div className="text-[12px] leading-[1.6]" style={{ breakInside: "avoid" }}>
      <div className="mb-3 flex items-start justify-between border-b-2 border-black pb-2">
        <div className="flex items-center gap-3">
          <img src="/nano-logo.svg" alt="" className="size-12" />
          <div>
            <div className="text-lg font-extrabold">{store.store_name}</div>
            {store.store_address && <div className="text-[11px]">{store.store_address}</div>}
            <div className="ltr text-right text-[11px]">{store.store_phone}</div>
          </div>
        </div>
        <div className="text-left">
          <div className="text-lg font-extrabold">کارت گرانتی باتری</div>
          <div className="ltr font-bold">{invoice.invoice_no}</div>
          <div>{formatDate(invoice.sale_date)}</div>
        </div>
      </div>

      <table className="w-full border-collapse">
        <tbody>
          <tr>
            <th className={head}>نام مشتری</th>
            <td className={cell}>
              {owner?.full_name}
              {owner?.father_name ? ` ولد ${owner.father_name}` : ""}
            </td>
            <th className={head}>تلفن</th>
            <td className={`${cell} ltr text-left`}>{owner?.phone}</td>
          </tr>
          <tr>
            <th className={head}>نوع باتری</th>
            <td className={cell}>{[invoice.bat_brand, invoice.bat_model].filter(Boolean).join(" ") || "—"}</td>
            <th className={head}>شماره سریال</th>
            <td className={`${cell} ltr text-left font-bold`}>{invoice.bat_serial ?? "—"}</td>
          </tr>
          <tr>
            <th className={head}>مشخصات</th>
            <td className={`${cell} latin-digits`}>{spec}</td>
            <th className={head}>تعداد</th>
            <td className={cell}>{formatNumber(invoice.bat_count ?? 1)}</td>
          </tr>
          <tr>
            <th className={head}>موترسایکل</th>
            <td className={cell}>
              {invoice.mc_brand} {invoice.mc_model}
            </td>
            <th className={head}>شماره شاسی</th>
            <td className={`${cell} ltr text-left`}>{invoice.mc_chassis_no}</td>
          </tr>
          <tr>
            <th className={head}>شروع گرانتی</th>
            <td className={cell} colSpan={3}>
              {formatDate(invoice.sale_date)}
            </td>
          </tr>
          <tr>
            <th className={head}>مدت</th>
            <td className={cell}>{formatNumber(invoice.bat_warranty_months)} ماه</td>
            <th className="border border-black bg-gray-200 px-2 py-1 text-right font-bold">ختم گرانتی</th>
            <td className="border border-black bg-gray-200 px-2 py-1 font-extrabold">{formatDate(invoice.bat_warranty_end)}</td>
          </tr>
        </tbody>
      </table>

      {store.warranty_terms_battery && (
        <div className="mt-3 border border-black bg-gray-50 px-2 py-1.5 text-[11px] leading-5">
          <b>شرایط گرانتی: </b>
          {store.warranty_terms_battery}
        </div>
      )}
    </div>
  );
}

export function WarrantyCardsPrint({
  invoice,
  owner,
  store,
}: {
  invoice: any;
  owner: any;
  store: Record<string, string>;
}) {
  return (
    <PrintArea>
      {invoice.bat_warranty_months > 0 ? (
        <WarrantyCardBody invoice={invoice} owner={owner} store={store} />
      ) : (
        <div className="p-6 text-center">این فاکتور گرانتی باتری ندارد.</div>
      )}
    </PrintArea>
  );
}
