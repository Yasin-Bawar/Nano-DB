import { faDigits, formatMoney } from "../lib/format";
import { PrintArea } from "./PrintArea";

export interface PartLabel {
  id: string;
  code?: string | null;
  sku?: string | null;
  name_fa: string;
  name_en?: string | null;
  barcode?: string | null;
  sale_price?: number | null;
  wholesale_price?: number | null;
  storage_location?: string | null;
  qr_text: string;
  qr_svg: string;
}

/**
 * A sheet of shelf labels, three to a row.
 *
 * The QR arrives from the core as an SVG fragment and is inlined as-is. That
 * is safe here and not a general licence: `labels.rs` builds the markup itself
 * from a QR matrix, so nothing a user typed reaches the document as markup —
 * the part number only ever becomes black and white squares.
 *
 * The code is **not** the price tag. It carries the part number, so scanning it
 * at the counter, on the receiving bench or during a count finds the part; the
 * price is printed for the customer to read and is expected to change without
 * the label being reprinted.
 */
export default function PartLabels({ rows }: { rows: PartLabel[] }) {
  return (
    <PrintArea>
      <div className="grid grid-cols-3 gap-2">
        {rows.map((r) => (
          <div key={r.id} className="flex break-inside-avoid items-center gap-2 border border-black p-2">
            {/* eslint-disable-next-line react/no-danger -- built by the core from a QR matrix, not from user text */}
            <div className="shrink-0 [&>svg]:size-[72px]" dangerouslySetInnerHTML={{ __html: r.qr_svg }} />
            <div className="min-w-0 flex-1 leading-tight">
              <div className="truncate text-[11px] font-bold">{r.name_fa}</div>
              <div className="ltr truncate text-[10px]">{r.sku ?? r.code ?? ""}</div>
              {r.storage_location && <div className="text-[9px]">قفسه: {r.storage_location}</div>}
              {!!r.sale_price && (
                <div className="num text-[11px] font-bold">{formatMoney(r.sale_price)}</div>
              )}
            </div>
          </div>
        ))}
      </div>
      <div className="mt-3 text-[9px]">تعداد لیبل: {faDigits(rows.length)}</div>
    </PrintArea>
  );
}
