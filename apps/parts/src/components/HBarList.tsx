import { formatMoney, formatNumber } from "../lib/format";

/**
 * Ranked horizontal bars (one hue). Used for "share of total" breakdowns where
 * the label matters more than the shape: by seller, by item type, by model.
 */
export function HBarList({ rows, money = true }: { rows: { label: string; value: number; sub?: string }[]; money?: boolean }) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  if (!rows.length) return <p className="py-6 text-center text-sm text-slate-400">داده‌ای برای این بازه نیست</p>;
  return (
    <ul className="space-y-3">
      {rows.map((r) => (
        <li key={r.label} className="text-sm">
          <div className="mb-1 flex justify-between gap-3">
            <span className="latin-digits truncate text-slate-700">{r.label}</span>
            <span className="flex shrink-0 items-baseline gap-2 font-semibold text-slate-800"><span>{money ? formatMoney(r.value) : formatNumber(r.value)}</span>{r.sub && <span className="text-xs font-normal text-slate-500">{r.sub}</span>}</span>
          </div>
          <div className="h-2 rounded-full bg-slate-100">
            <div className="h-2 rounded-full bg-[#059669]" style={{ width: `${Math.max(2, (r.value / max) * 100)}%` }} />
          </div>
        </li>
      ))}
    </ul>
  );
}
