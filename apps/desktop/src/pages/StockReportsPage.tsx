import { useState } from "react";
import { Link } from "react-router-dom";
import { Printer } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { faDigits, formatDate, formatMoney, todayIso } from "../lib/format";
import { DOC_KINDS, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { BarChart, dailySeries } from "../components/BarChart";
import { HBarList } from "../components/HBarList";
import { SearchInput } from "../components/inputs";
import { Button, Card, ErrorBox, InfoRow, PageHeader, Spinner, Tabs } from "../components/ui";
import { PrintArea, PrintHeader, printNow } from "../print/PrintArea";

type Tab = "valuation" | "worker" | "movements";

/** Days in the chosen period, so the daily chart has one slot per day. */
function dayCount(range: Range): number {
  if (!range.from || !range.to) return 30;
  const ms = Date.parse(`${range.to}T00:00:00Z`) - Date.parse(`${range.from}T00:00:00Z`);
  return Math.max(1, Math.min(120, Math.round(ms / 86_400_000) + 1));
}

export default function StockReportsPage() {
  const [tab, setTab] = useState<Tab>("valuation");
  return (
    <div>
      <PageHeader title="گزارش‌های انبار" />
      <div className="mb-4">
        <Tabs
          value={tab}
          onChange={setTab}
          tabs={[
            { value: "valuation", label: "موجودی و ارزش" },
            { value: "worker", label: "ارسال به کارگر" },
            { value: "movements", label: "خلاصه حرکات" },
          ]}
        />
      </div>
      {tab === "valuation" && <Valuation />}
      {tab === "worker" && <ByWorker />}
      {tab === "movements" && <MovementSummary />}
    </div>
  );
}

/**
 * What is on the shelves and what it cost.
 *
 * The value of a part is its quantity times the **weighted average** of the
 * prices actually paid for it, not the last price — that is the figure that
 * survives buying the same part at different prices, which is normal here.
 */
function Valuation() {
  const [q, setQ] = useState("");
  const dq = useDebounced(q);
  const { data, loading, error } = useRpc<{
    rows: any[];
    total_value: number;
    total_qty: number;
    unpriced_parts: number;
  }>("stock_reports.valuation", { q: dq, limit: 1000 });
  const store = useRpc<Record<string, string>>("settings.get");

  if (loading && !data) return <Spinner />;
  return (
    <div>
      <ErrorBox message={error} />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="نام قطعه یا کود پرزه..." />
        <Button className="ms-auto" icon={<Printer className="size-4" />} onClick={printNow}>
          چاپ
        </Button>
      </div>

      <div className="mb-4 grid gap-4 md:grid-cols-3">
        <Card title="ارزش کل موجودی">
          <div className="text-2xl font-bold text-ink">{formatMoney(data?.total_value ?? 0)}</div>
          <p className="mt-1 text-xs text-slate-500">به میانگین موزون قیمت خرید</p>
        </Card>
        <Card title="تعداد کل">
          <div className="num text-2xl font-bold text-ink">{faDigits(data?.total_qty ?? 0)}</div>
          <p className="mt-1 text-xs text-slate-500">مجموع دانه‌های موجود در انبار و فروشگاه</p>
        </Card>
        <Card title="بدون قیمت">
          <div className="num text-2xl font-bold text-amber-700">{faDigits(data?.unpriced_parts ?? 0)}</div>
          {/* Valuing these at zero would understate the stock, so they are
              reported instead of guessed. */}
          <p className="mt-1 text-xs text-slate-500">قطعاتی که موجودی دارند ولی قیمت خریدی برایشان ثبت نشده</p>
        </Card>
      </div>

      <DataTable
        loading={loading}
        rows={data?.rows}
        empty="قطعه‌ای پیدا نشد"
        columns={[
          { key: "sku", header: "کود پرزه", render: (r) => <span className="ltr text-xs">{r.sku ?? "—"}</span> },
          { key: "name_fa", header: "نام", sortable: true, render: (r) => <span className="font-medium">{r.name_fa}</span> },
          { key: "category_name", header: "دسته‌بندی", render: (r) => r.category_name ?? "—" },
          {
            key: "on_hand",
            header: "موجودی",
            align: "end",
            sortable: true,
            render: (r) => (
              <span className="num">
                {faDigits(r.on_hand)} <span className="text-xs text-slate-400">{UNITS[r.unit] ?? ""}</span>
              </span>
            ),
          },
          {
            key: "avg_cost",
            header: "میانگین خرید",
            align: "end",
            sortable: true,
            render: (r) => (r.avg_cost == null ? <span className="text-amber-700">ثبت نشده</span> : formatMoney(r.avg_cost)),
          },
          {
            key: "value",
            header: "ارزش",
            align: "end",
            sortable: true,
            render: (r) => (r.value == null ? "—" : <span className="font-semibold">{formatMoney(r.value)}</span>),
          },
        ]}
      />

      {store.data && (
        <PrintArea>
          <PrintHeader store={store.data} title="گزارش موجودی و ارزش انبار" number="" date={formatDate(new Date().toISOString().slice(0, 10))} />
          <table className="w-full border-collapse">
            <thead>
              <tr className="border-y border-black">
                <th className="py-1 text-right">قطعه</th>
                <th className="w-24 py-1 text-right">کود</th>
                <th className="w-20 py-1 text-right">موجودی</th>
                <th className="w-24 py-1 text-right">میانگین</th>
                <th className="w-28 py-1 text-right">ارزش</th>
              </tr>
            </thead>
            <tbody>
              {(data?.rows ?? []).filter((r) => r.on_hand !== 0).map((r) => (
                <tr key={r.id} className="border-b border-slate-300">
                  <td className="py-0.5">{r.name_fa}</td>
                  <td className="ltr py-0.5">{r.sku ?? "—"}</td>
                  <td className="py-0.5">{faDigits(r.on_hand)}</td>
                  <td className="py-0.5">{r.avg_cost == null ? "—" : formatMoney(r.avg_cost)}</td>
                  <td className="py-0.5">{r.value == null ? "—" : formatMoney(r.value)}</td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr className="border-t border-black font-bold">
                <td className="py-1" colSpan={4}>
                  ارزش کل
                </td>
                <td className="py-1">{formatMoney(data?.total_value ?? 0)}</td>
              </tr>
            </tfoot>
          </table>
        </PrintArea>
      )}
    </div>
  );
}

/** Who carried what to the shop: the report the shop owner asked for. */
function ByWorker() {
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const { data, loading, error } = useRpc<{ workers: any[]; parts: any[] }>("stock_reports.by_worker", {
    from: range.from,
    to: range.to,
  });

  return (
    <div>
      <ErrorBox message={error} />
      <div className="mb-4">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(pr, r) => {
            setPreset(pr);
            setRange(r);
          }}
        />
      </div>
      {loading && !data ? (
        <Spinner />
      ) : (
        <div className="grid gap-4 lg:grid-cols-2">
          <Card title="کارگرها">
            {data?.workers.length === 0 ? (
              <p className="text-sm text-slate-500">در این بازه چیزی به فروشگاه ارسال نشده است.</p>
            ) : (
              <DataTable
                rows={data?.workers}
                rowKey={(r) => r.name}
                empty="موردی نیست"
                columns={[
                  { key: "name", header: "کارگر", render: (r) => <span className="font-medium">{r.name}</span> },
                  { key: "dispatch_count", header: "دفعات", align: "end", sortable: true, render: (r) => faDigits(r.dispatch_count) },
                  { key: "part_count", header: "قطعات", align: "end", render: (r) => faDigits(r.part_count) },
                  {
                    key: "total_qty",
                    header: "تعداد کل",
                    align: "end",
                    sortable: true,
                    render: (r) => <span className="num font-semibold">{faDigits(r.total_qty)}</span>,
                  },
                  { key: "last_date", header: "آخرین", render: (r) => formatDate(r.last_date) },
                ]}
              />
            )}
          </Card>
          <Card title="بیشترین قطعات ارسالی">
            {/* Quantities, not money: the question is which parts the
                counter gets through. */}
            <HBarList
              money={false}
              rows={(data?.parts ?? []).slice(0, 12).map((p) => ({
                label: p.name_fa,
                value: p.total_qty,
                sub: `${faDigits(p.dispatch_count)} بار`,
              }))}
            />
          </Card>
        </div>
      )}
    </div>
  );
}

/** How much came in and how much went out, by kind and by day. */
function MovementSummary() {
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const { data, loading, error } = useRpc<{ by_kind: any[]; daily: any[] }>("stock_reports.movements", {
    from: range.from,
    to: range.to,
  });

  return (
    <div>
      <ErrorBox message={error} />
      <div className="mb-4">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(pr, r) => {
            setPreset(pr);
            setRange(r);
          }}
        />
      </div>
      {loading && !data ? (
        <Spinner />
      ) : (
        <div className="grid gap-4 lg:grid-cols-2">
          <Card title="به تفکیک نوع سند">
            {data?.by_kind.length === 0 ? (
              <p className="text-sm text-slate-500">در این بازه حرکتی نبوده است.</p>
            ) : (
              <div>
                {data?.by_kind.map((k) => (
                  <InfoRow key={k.kind} label={DOC_KINDS[k.kind]?.label ?? k.kind}>
                    <span className="num">
                      <span className="text-emerald-700">+{faDigits(k.qty_in)}</span>
                      {k.qty_out > 0 && <span className="ms-2 text-red-700">−{faDigits(k.qty_out)}</span>}
                      <span className="ms-2 text-xs text-slate-400">{faDigits(k.doc_count)} سند</span>
                    </span>
                  </InfoRow>
                ))}
              </div>
            )}
          </Card>
          {/* Two single-series charts rather than one stacked: receiving and
              dispatching are separate questions, and overlaying them invites
              reading a move as an arrival. */}
          <Card title="رسید روزانه">
            <BarChart
              money={false}
              data={dailySeries(
                (data?.daily ?? []).map((d) => ({ date: d.day, total: d.received })),
                range.from ?? todayIso(),
                dayCount(range),
              )}
            />
          </Card>
          <Card title="ارسال روزانه به فروشگاه">
            <BarChart
              money={false}
              data={dailySeries(
                (data?.daily ?? []).map((d) => ({ date: d.day, total: d.dispatched })),
                range.from ?? todayIso(),
                dayCount(range),
              )}
            />
          </Card>
        </div>
      )}
      <p className="mt-4 text-xs text-slate-400">
        «ارسال به فروشگاه» جنس را از انبار به فروشگاه می‌برد و از مجموع دارایی کم نمی‌کند؛ برای دیدن موجودی هر محل به{" "}
        <Link to="/stock" className="text-brand-700 hover:underline">
          موجودی
        </Link>{" "}
        بروید.
      </p>
    </div>
  );
}
