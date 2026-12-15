import { useMemo, useRef, useState, type ReactNode } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { cx, EmptyState, Spinner } from "./ui";

export interface Column<T> {
  key: string;
  header: string;
  render?: (row: T) => ReactNode;
  /** Value used for sorting (defaults to row[key]). */
  sortValue?: (row: T) => string | number | null | undefined;
  align?: "start" | "end" | "center";
  className?: string;
  sortable?: boolean;
}

/**
 * Keyboard friendly table: ↑/↓ moves the selection, Enter opens the row.
 * Click a header to sort.
 */
export function DataTable<T extends Record<string, any>>({
  columns,
  rows,
  loading,
  onRowClick,
  rowKey = (r) => r.id,
  empty = "موردی پیدا نشد",
  rowClassName,
  footer,
}: {
  columns: Column<T>[];
  rows: T[] | null | undefined;
  loading?: boolean;
  onRowClick?: (row: T) => void;
  rowKey?: (row: T) => string;
  empty?: string;
  rowClassName?: (row: T) => string | undefined;
  footer?: ReactNode;
}) {
  const [sort, setSort] = useState<{ key: string; dir: 1 | -1 } | null>(null);
  const [active, setActive] = useState(-1);
  const body = useRef<HTMLTableSectionElement>(null);

  const sorted = useMemo(() => {
    const list = rows ? [...rows] : [];
    if (!sort) return list;
    const col = columns.find((c) => c.key === sort.key);
    const val = (r: T) => (col?.sortValue ? col.sortValue(r) : r[sort.key]);
    return list.sort((a, b) => {
      const x = val(a);
      const y = val(b);
      if (x === y) return 0;
      if (x === null || x === undefined) return 1;
      if (y === null || y === undefined) return -1;
      return (typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), "fa")) * sort.dir;
    });
  }, [rows, sort, columns]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (!sorted.length) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = Math.max(0, Math.min(sorted.length - 1, active + (e.key === "ArrowDown" ? 1 : -1)));
      setActive(next);
      body.current?.children[next]?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter" && active >= 0 && onRowClick) {
      e.preventDefault();
      onRowClick(sorted[active]);
    }
  };

  if (loading && !rows) return <Spinner />;

  return (
    <div className="overflow-x-auto rounded-xl border border-slate-200 bg-white shadow-sm focus:outline-none focus-visible:ring-2 focus-visible:ring-brand-500" tabIndex={0} onKeyDown={onKeyDown}>
      <table className="w-full text-sm">
        <thead className="sticky top-0 z-10 bg-slate-50 text-slate-500">
          <tr>
            {columns.map((c) => (
              <th
                key={c.key}
                scope="col"
                className={cx(
                  "border-b border-slate-200 px-4 py-3 font-medium whitespace-nowrap select-none",
                  c.align === "end" ? "text-end" : c.align === "center" ? "text-center" : "text-start",
                  c.sortable !== false && "cursor-pointer hover:text-slate-800",
                  c.className,
                )}
                onClick={() =>
                  c.sortable !== false && setSort((s) => (s?.key === c.key ? (s.dir === 1 ? { key: c.key, dir: -1 } : null) : { key: c.key, dir: 1 }))
                }
              >
                <span className="inline-flex items-center gap-1">
                  {c.header}
                  {sort?.key === c.key && (sort.dir === 1 ? <ChevronUp className="size-3.5" /> : <ChevronDown className="size-3.5" />)}
                </span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody ref={body}>
          {sorted.map((r, i) => (
            <tr
              key={rowKey(r)}
              onClick={() => {
                setActive(i);
                onRowClick?.(r);
              }}
              className={cx(
                "border-b border-slate-100 last:border-0",
                onRowClick && "cursor-pointer hover:bg-brand-50/50",
                i === active && "bg-brand-50",
                rowClassName?.(r),
              )}
            >
              {columns.map((c) => (
                <td
                  key={c.key}
                  className={cx("px-4 py-2.5", c.align === "end" ? "text-end" : c.align === "center" ? "text-center" : "text-start", c.className)}
                >
                  {c.render ? c.render(r) : (r[c.key] ?? "—")}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
        {footer && <tfoot className="bg-slate-50 font-semibold">{footer}</tfoot>}
      </table>
      {!loading && sorted.length === 0 && <EmptyState title={empty} />}
    </div>
  );
}
