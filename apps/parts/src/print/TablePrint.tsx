import type { ReactNode } from "react";
import { formatDateTime } from "../lib/format";
import { PrintArea } from "./PrintArea";

/** Generic printable report: title, optional summary lines, and a table. */
export function TablePrint({ title, subtitle, summary, columns, rows }: {
  title: string;
  subtitle?: string;
  summary?: { label: string; value: ReactNode }[];
  columns: { header: string; cell: (r: any) => ReactNode }[];
  rows: any[];
}) {
  return (
    <PrintArea>
      <div className="mb-4 flex items-end justify-between border-b-2 border-black pb-2">
        <div>
          <div className="text-lg font-extrabold">{title}</div>
          {subtitle && <div>{subtitle}</div>}
        </div>
        <div className="text-[11px]">NANO — چاپ: {formatDateTime(new Date().toISOString())}</div>
      </div>
      {summary && (
        <div className="mb-3 flex flex-wrap gap-x-8 gap-y-1">
          {summary.map((s) => <div key={s.label}>{s.label}: <b>{s.value}</b></div>)}
        </div>
      )}
      <table className="w-full border-collapse">
        <thead>
          <tr className="bg-gray-100">{columns.map((c) => <th key={c.header} className="border border-gray-400 px-2 py-1 text-right">{c.header}</th>)}</tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={r.id ?? i}>{columns.map((c) => <td key={c.header} className="border border-gray-400 px-2 py-1">{c.cell(r)}</td>)}</tr>
          ))}
        </tbody>
      </table>
    </PrintArea>
  );
}
