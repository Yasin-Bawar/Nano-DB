import { formatDate, formatMoney, formatNumber, formatUsd, totalAfn } from "../lib/format";
import { CHEMISTRY } from "../lib/labels";
import { PrintArea, PrintHeader } from "./PrintArea";

/**
 * The invoice as a ruled grid, the way a shop ledger is laid out: every fact in
 * a labelled cell, nothing floating in prose. Sized for A4 (the page margins
 * come from the `@media print` rules in `index.css`).
 */

/** A heading that spans the whole grid and names the block beneath it. */
function Section({ title }: { title: string }) {
  return (
    <tr>
      <th colSpan={4} className="border border-black bg-gray-200 px-2 py-1 text-right text-[12px] font-bold">
        {title}
      </th>
    </tr>
  );
}

/** Two label/value pairs on one row, or one pair spanning the full width. */
function Pair({
  label,
  value,
  label2,
  value2,
  wide,
  ltr,
  strong,
}: {
  label: string;
  value: React.ReactNode;
  label2?: string;
  value2?: React.ReactNode;
  wide?: boolean;
  ltr?: boolean;
  strong?: boolean;
}) {
  const cell = "border border-black px-2 py-[3px] align-top";
  const head = `${cell} w-[18%] bg-gray-50 font-bold`;
  return (
    <tr>
      <th className={`${head} text-right`}>{label}</th>
      <td className={`${cell} ${ltr ? "ltr text-left" : ""} ${strong ? "font-bold" : ""}`} colSpan={wide ? 3 : 1}>
        {value ?? "—"}
      </td>
      {!wide && (
        <>
          <th className={`${head} text-right`}>{label2 ?? ""}</th>
          <td className={cell}>{value2 ?? (label2 ? "—" : "")}</td>
        </>
      )}
    </tr>
  );
}

/** `data` is the `invoices.get` response. */
export function InvoicePrint({ data }: { data: any }) {
  const { invoice: inv, buyer, owner, transfers, visits, store } = data;
  const voided = inv.status === "voided";
  const total = totalAfn(inv.amount, inv.amount_usd, inv.exchange_rate);
  const cell = "border border-black px-2 py-[3px] align-top";

  return (
    <PrintArea>
      <div className="print-page text-[12px] leading-[1.6]">
        <PrintHeader
          store={store}
          title={voided ? "فاکتور فروش (باطل شده)" : "فاکتور فروش"}
          number={inv.invoice_no}
          date={formatDate(inv.sale_date)}
        />

        <table className="w-full border-collapse">
          <tbody>
            <Section title="مشخصات مشتری" />
            <Pair
              label="نام"
              value={
                <>
                  {owner?.full_name}
                  {owner?.father_name ? ` ولد ${owner.father_name}` : ""}
                  {owner?.grandfather_name ? ` بن ${owner.grandfather_name}` : ""}
                </>
              }
              label2="تذکره"
              value2={<span className="ltr">{owner?.national_id ?? "—"}</span>}
            />
            <Pair
              label="تلفن"
              value={<span className="ltr">{owner?.phone}</span>}
              label2="تلفن دوم"
              value2={<span className="ltr">{owner?.phone2 ?? "—"}</span>}
            />
            <Pair label="ولایت" value={owner?.province ?? "—"} label2="آدرس" value2={owner?.address ?? "—"} />
            {inv.is_transferred && buyer && (
              <Pair
                label="خریدار اول"
                wide
                value={
                  <>
                    {buyer.full_name} <span className="ltr">{buyer.phone}</span> — فاکتور به نام این شخص صادر شده بود
                  </>
                }
              />
            )}

            <Section title="موترسایکل برقی" />
            <Pair label="نوع" value={inv.mc_brand} label2="مدل" value2={inv.mc_model} />
            <Pair
              label="شماره شاسی"
              value={<span className="ltr font-bold">{inv.mc_chassis_no}</span>}
              label2="شماره موتور"
              value2={<span className="ltr">{inv.mc_motor_no ?? "—"}</span>}
            />
            <Pair label="رنگ" wide value={inv.mc_color ?? "—"} />
            <Pair
              label="قدرت موتور"
              wide
              value={inv.mc_motor_power_w ? `${formatNumber(inv.mc_motor_power_w)} وات` : "—"}
            />

            <Section title="باتری" />
            <Pair
              label="نوع"
              value={[inv.bat_brand, inv.bat_model].filter(Boolean).join(" ") || "—"}
              label2="شماره سریال"
              value2={<span className="ltr font-bold">{inv.bat_serial ?? "—"}</span>}
            />
            <Pair
              label="ترکیب و مشخصات"
              value={
                <span className="latin-digits">
                  {[
                    inv.bat_chemistry && CHEMISTRY[inv.bat_chemistry],
                    inv.bat_voltage && `${inv.bat_voltage}V`,
                    inv.bat_capacity_ah && `${inv.bat_capacity_ah}Ah`,
                  ]
                    .filter(Boolean)
                    .join(" ") || "—"}
                </span>
              }
              label2="تعداد"
              value2={formatNumber(inv.bat_count ?? 1)}
            />
            <Pair
              label="گرانتی باتری"
              wide
              strong
              value={
                inv.bat_warranty_months
                  ? `${formatNumber(inv.bat_warranty_months)} ماه — تا ${formatDate(inv.bat_warranty_end)}`
                  : "ندارد"
              }
            />

            <Section title="آچارکشی رایگان" />
            <Pair
              label="مراجعه رایگان"
              value={inv.free_service_months ? `${formatNumber(inv.free_service_visits)} بار` : "ندارد"}
              label2="تا تاریخ"
              value2={inv.free_service_months ? formatDate(inv.free_service_end) : "—"}
            />
            {!!inv.free_service_months && (
              <Pair
                label="استفاده شده"
                wide
                value={`${formatNumber(inv.free_used ?? 0)} بار — باقی‌مانده: ${formatNumber(inv.free_remaining ?? 0)} بار`}
              />
            )}

            <Section title="مبلغ" />
            <Pair
              label="نرخ تبادله"
              value={inv.exchange_rate ? `${formatNumber(inv.exchange_rate)} افغانی برای ۱ دالر` : "—"}
              label2="دریافتی به دالر"
              value2={inv.amount_usd ? formatUsd(inv.amount_usd) : "—"}
            />
            <tr>
              <th className="border border-black bg-gray-50 px-2 py-1 text-right font-bold">دریافتی به افغانی</th>
              <td className="border border-black px-2 py-1">{formatMoney(inv.amount)}</td>
              <th className="border border-black bg-gray-200 px-2 py-1 text-right font-bold">مجموع</th>
              <td className="border border-black bg-gray-200 px-2 py-1 text-base font-extrabold">{formatMoney(total)}</td>
            </tr>
            {inv.notes && <Pair label="یادداشت" wide value={inv.notes} />}
            {voided && <Pair label="دلیل ابطال" wide strong value={inv.void_reason} />}
          </tbody>
        </table>

        {transfers?.length > 0 && (
          <table className="mt-4 w-full border-collapse">
            <thead>
              <tr>
                {["تاریخ", "از", "به", "یادداشت"].map((h) => (
                  <th key={h} className="border border-black bg-gray-200 px-2 py-1 text-right font-bold">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {transfers.map((t: any) => (
                <tr key={t.id}>
                  <td className={cell}>{formatDate(t.transfer_date)}</td>
                  <td className={cell}>{t.from_name ?? "—"}</td>
                  <td className={cell}>{t.to_name ?? "—"}</td>
                  <td className={cell}>{t.note ?? "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}

        {visits?.length > 0 && (
          <table className="mt-4 w-full border-collapse">
            <thead>
              <tr>
                {["تاریخ مراجعه", "نوع", "کار انجام شده", "هزینه"].map((h) => (
                  <th key={h} className="border border-black bg-gray-200 px-2 py-1 text-right font-bold">
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {visits.map((v: any) => (
                <tr key={v.id}>
                  <td className={cell}>{formatDate(v.visit_date)}</td>
                  <td className={cell}>{v.is_free ? "رایگان" : "پولی"}</td>
                  <td className={cell}>{v.work_done ?? "—"}</td>
                  <td className={cell}>{v.charge ? formatMoney(v.charge) : "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}

      </div>
    </PrintArea>
  );
}
