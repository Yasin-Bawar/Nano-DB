import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Boxes } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { faDigits, formatNumber } from "../lib/format";
import { STOCK_STATE, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { SearchInput } from "../components/inputs";
import { Button, EmptyState, ErrorBox, PageHeader, StatusBadge, Tabs } from "../components/ui";

type Tab = "all" | "low" | "out";

function stockState(row: { on_hand: number; min_stock: number | null }) {
  if (row.on_hand <= 0) return "out";
  if ((row.min_stock ?? 0) > 0 && row.on_hand <= (row.min_stock ?? 0)) return "low";
  return "ok";
}

/**
 * How much of each part the business holds, split between the store house and
 * the shop.
 *
 * Every figure here is summed from the ledger, so the two columns always add
 * up to the total and there is nothing to type into.
 */
export default function StockPage() {
  const navigate = useNavigate();
  const [tab, setTab] = useState<Tab>("all");
  const [q, setQ] = useState("");
  const dq = useDebounced(q);

  const { data, loading, error } = useRpc<{ rows: any[]; total: number }>("stock.balances", {
    q: dq,
    stock_state: tab === "all" ? null : tab,
    limit: 1000,
  });
  // The alert counts come from the dashboard, which computes them the same way
  // the filters do, so the tab badges never disagree with the lists.
  const summary = useRpc<{ low_stock: number; out_of_stock: number; part_count: number }>("stock_reports.dashboard");

  return (
    <div>
      <PageHeader
        title="موجودی"
        subtitle={data ? `${formatNumber(data.total)} قطعه` : undefined}
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="نام قطعه، کود پرزه یا محل..." autoFocus />
            <Button onClick={() => navigate("/movements")}>حرکات انبار</Button>
          </>
        }
      />

      <div className="mb-4">
        <Tabs
          value={tab}
          onChange={setTab}
          tabs={[
            { value: "all", label: "همه", count: summary.data?.part_count },
            { value: "low", label: "موجودی کم", count: summary.data?.low_stock },
            { value: "out", label: "تمام شده", count: summary.data?.out_of_stock },
          ]}
        />
      </div>

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/parts/${r.id}`)}
        empty={tab === "all" ? "قطعه‌ای پیدا نشد" : "در این وضعیت قطعه‌ای نیست"}
        columns={[
          { key: "sku", header: "کود پرزه", render: (r) => <span className="ltr text-xs font-medium">{r.sku ?? "—"}</span> },
          {
            key: "name_fa",
            header: "نام",
            sortable: true,
            render: (r) => (
              <div>
                <div className="font-medium">{r.name_fa}</div>
                {r.name_en && <div className="ltr text-xs text-slate-400">{r.name_en}</div>}
              </div>
            ),
          },
          { key: "category_name", header: "دسته‌بندی", render: (r) => r.category_name ?? "—" },
          {
            key: "in_warehouse",
            header: "در انبار",
            align: "end",
            sortable: true,
            render: (r) => <span className="num font-semibold">{faDigits(r.in_warehouse)}</span>,
          },
          {
            key: "in_shop",
            header: "در فروشگاه",
            align: "end",
            sortable: true,
            render: (r) => <span className="num text-slate-600">{faDigits(r.in_shop)}</span>,
          },
          {
            key: "on_hand",
            header: "جمع",
            align: "end",
            sortable: true,
            render: (r) => (
              <span className="num font-bold">
                {faDigits(r.on_hand)} <span className="text-xs font-normal text-slate-400">{UNITS[r.unit] ?? ""}</span>
              </span>
            ),
          },
          {
            key: "state",
            header: "وضعیت",
            sortValue: (r) => stockState(r),
            render: (r) => <StatusBadge map={STOCK_STATE} value={stockState(r)} />,
          },
          { key: "min_stock", header: "حد اقل", align: "end", render: (r) => (r.min_stock ? faDigits(r.min_stock) : "—") },
          {
            key: "storage_location",
            header: "محل",
            render: (r) => (r.storage_location ? <span className="ltr text-xs">{r.storage_location}</span> : "—"),
          },
        ]}
      />

      {!loading && data?.rows.length === 0 && tab === "all" && !q && (
        <EmptyState icon={<Boxes className="size-8" />} title="هنوز موجودی‌ای ثبت نشده">
          اول قطعات را در «قطعات» ثبت کنید، بعد با «رسید جنس» موجودی اولیه را وارد کنید.
        </EmptyState>
      )}
    </div>
  );
}
