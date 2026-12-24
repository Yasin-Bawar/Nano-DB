import { useEffect, useState, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import { Printer } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { daysUntil, formatDate, formatMoney, formatNumber, formatUsd, isoToJalali } from "../lib/format";
import { DARI_MONTHS } from "../lib/jalali";
import { BarChart, dailySeries, type BarDatum } from "../components/BarChart";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { HBarList } from "../components/HBarList";
import { Button, Card, ErrorBox, PageHeader, Spinner, Tabs } from "../components/ui";
import { TablePrint } from "../print/TablePrint";
import { printNow } from "../print/PrintArea";

type Tab = "invoices" | "windows";

function Kpi({ label, value, sub }: { label: string; value: ReactNode; sub?: ReactNode }) {
  return (
    <div className="rounded-xl border border-slate-200 bg-white p-4">
      <div className="text-xs text-slate-500">{label}</div>
      <div className="mt-1 text-xl font-bold text-slate-800">{value}</div>
      {sub && <div className="mt-1 text-xs text-slate-500">{sub}</div>}
    </div>
  );
}

function spanDays(from: string, to: string) {
  return Math.round((Date.parse(to) - Date.parse(from)) / 86400000) + 1;
}

/** Long ranges are grouped by Solar Hijri month so the bars stay readable. */
function seriesFor(rows: any[], from: string, to: string): BarDatum[] {
  const days = spanDays(from, to);
  if (days <= 62) return dailySeries(rows, from, days);
  const map = new Map<string, BarDatum & { count: number }>();
  for (const r of rows) {
    const { jy, jm } = isoToJalali(r.date);
    const key = `${jy}-${String(jm).padStart(2, "0")}`;
    const cur = map.get(key) ?? { key, label: `${DARI_MONTHS[jm - 1]} ${formatNumber(jy).slice(-2)}`, value: 0, count: 0 };
    cur.value += r.total;
    cur.count += r.count;
    cur.detail = `${DARI_MONTHS[jm - 1]} ${formatNumber(jy)} · ${formatNumber(cur.count)} فاکتور`;
    map.set(key, cur);
  }
  return [...map.values()].sort((a, b) => a.key.localeCompare(b.key));
}

export default function ReportsPage() {
  const [tab, setTab] = useState<Tab>("invoices");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const [printing, setPrinting] = useState(false);

  useEffect(() => {
    if (!printing) return;
    printNow();
    const done = () => setPrinting(false);
    window.addEventListener("afterprint", done);
    return () => window.removeEventListener("afterprint", done);
  }, [printing]);

  return (
    <div className="space-y-5">
      <PageHeader
        title="گزارش‌ها"
        actions={
          <>
            {tab === "invoices" && (
              <DateRangeFilter
                preset={preset}
                range={range}
                onChange={(p, r) => {
                  setPreset(p);
                  setRange(r);
                }}
              />
            )}
            <Button icon={<Printer className="size-4" />} onClick={() => setPrinting(true)}>
              چاپ
            </Button>
          </>
        }
      />
      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { value: "invoices", label: "فروش" },
          { value: "windows", label: "گرانتی و آچارکشی" },
        ]}
      />
      {tab === "invoices" ? <InvoiceReport range={range} printing={printing} /> : <WindowsReport printing={printing} />}
    </div>
  );
}

function InvoiceReport({ range, printing }: { range: Range; printing: boolean }) {
  const { data, error, loading } = useRpc<any>("reports.invoices", { from: range.from, to: range.to });
  if (loading && !data) return <Spinner />;
  if (!data) return <ErrorBox message={error} />;
  const s = data.summary ?? {};
  const avg = s.count > 0 ? Math.round(s.amount / s.count) : 0;

  return (
    <div className="space-y-5">
      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <Kpi label="تعداد فاکتور" value={formatNumber(s.count)} sub={`باطل شده: ${formatNumber(data.voided_count)}`} />
        <Kpi label="مجموع دریافتی" value={formatMoney(s.amount)} sub={s.amount_usd ? formatUsd(s.amount_usd) : undefined} />
        <Kpi label="میانگین هر فاکتور" value={formatMoney(avg)} />
        <Kpi
          label="مراجعه‌ها"
          value={formatNumber(data.visits?.count ?? 0)}
          sub={`رایگان: ${formatNumber(data.visits?.free_count ?? 0)} — دریافتی: ${formatMoney(data.visits?.charged ?? 0)}`}
        />
      </div>

      <Card title="دریافتی در بازه">
        <BarChart data={seriesFor(data.by_day ?? [], data.from, data.to)} />
      </Card>

      <div className="grid gap-5 lg:grid-cols-2">
        <Card title="بر اساس مدل موترسایکل">
          <HBarList
            rows={(data.by_model ?? []).map((r: any) => ({
              label: r.model,
              value: r.total,
              sub: `${formatNumber(r.count)} عدد`,
            }))}
          />
        </Card>
        <Card title="بر اساس فروشنده">
          <HBarList
            rows={(data.by_seller ?? []).map((r: any) => ({
              label: r.seller,
              value: r.total,
              sub: `${formatNumber(r.count)} فاکتور`,
            }))}
          />
        </Card>
        <Card title="بر اساس باتری">
          <HBarList
            rows={(data.by_battery ?? []).map((r: any) => ({
              label: `${r.brand} (${r.chemistry})`,
              value: r.count,
            }))}
            money={false}
          />
        </Card>
        <Card title="انتقال مالکیت">
          <p className="py-6 text-center">
            <span className="block text-3xl font-bold text-slate-800">{formatNumber(data.transfer_count)}</span>
            <span className="mt-1 block text-sm text-slate-500">موترسایکل در این بازه صاحب جدید گرفته</span>
          </p>
        </Card>
      </div>

      {printing && (
        <TablePrint
          title="گزارش فروش"
          subtitle={`${formatDate(data.from)} تا ${formatDate(data.to)}`}
          summary={[
            { label: "تعداد فاکتور", value: formatNumber(s.count) },
            { label: "مجموع دریافتی", value: formatMoney(s.amount) },
            { label: "دریافتی به دالر", value: formatUsd(s.amount_usd) },
            { label: "میانگین هر فاکتور", value: formatMoney(avg) },
            { label: "انتقال مالکیت", value: formatNumber(data.transfer_count) },
          ]}
          columns={[
            { header: "مدل", cell: (r: any) => r.model },
            { header: "تعداد", cell: (r: any) => formatNumber(r.count) },
            { header: "مجموع", cell: (r: any) => formatMoney(r.total) },
          ]}
          rows={data.by_model ?? []}
        />
      )}
    </div>
  );
}

function WindowsReport({ printing }: { printing: boolean }) {
  const navigate = useNavigate();
  const [days, setDays] = useState(30);
  const { data, error, loading } = useRpc<any>("reports.windows", { days });
  if (loading && !data) return <Spinner />;
  if (!data) return <ErrorBox message={error} />;
  const warranty = data.expiring?.warranty ?? [];
  const free = data.expiring?.free_service ?? [];

  const columns = [
    { key: "invoice_no", header: "فاکتور", render: (r: any) => <span className="ltr">{r.invoice_no}</span> },
    { key: "owner_name", header: "مالک", render: (r: any) => r.owner_name ?? "—" },
    { key: "owner_phone", header: "تلفن", render: (r: any) => <span className="ltr">{r.owner_phone ?? "—"}</span> },
    {
      key: "mc",
      header: "موترسایکل",
      render: (r: any) => (
        <>
          {r.mc_brand} {r.mc_model}
          {r.mc_chassis_no && <span className="ms-2 text-xs text-slate-500 ltr">{r.mc_chassis_no}</span>}
        </>
      ),
    },
    { key: "end_date", header: "تاریخ ختم", render: (r: any) => formatDate(r.end_date) },
    {
      key: "left",
      header: "باقی‌مانده",
      render: (r: any) => {
        const n = daysUntil(r.end_date);
        return <span className={n <= 7 ? "font-semibold text-red-600" : "text-amber-700"}>{n >= 0 ? `${formatNumber(n)} روز` : "ختم شده"}</span>;
      },
    },
  ];

  return (
    <div className="space-y-5">
      <div className="grid gap-4 sm:grid-cols-3">
        <Kpi label="فاکتورهای دارای گرانتی فعال" value={formatNumber(data.warranty_active)} />
        <Kpi label="آچارکشی رایگان فعال" value={formatNumber(data.free_service_active)} />
        <Kpi
          label="بازه هشدار"
          value={
            <select
              value={days}
              onChange={(e) => setDays(Number(e.target.value))}
              className="rounded-lg border border-slate-300 px-2 py-1 text-base"
              aria-label="بازه هشدار"
            >
              {[7, 30, 60, 90].map((n) => (
                <option key={n} value={n}>
                  {formatNumber(n)} روز
                </option>
              ))}
            </select>
          }
        />
      </div>

      <Card title={`گرانتی‌هایی که در ${formatNumber(days)} روز آینده ختم می‌شوند`}>
        <DataTable rows={warranty} columns={columns} onRowClick={(r) => navigate(`/invoices/${r.id}`)} empty="موردی نیست" />
      </Card>
      <Card title={`آچارکشی رایگانی که در ${formatNumber(days)} روز آینده ختم می‌شود`}>
        <DataTable
          rows={free}
          columns={[
            ...columns,
            {
              key: "used",
              header: "مراجعه",
              render: (r: any) => `${formatNumber(r.free_used ?? 0)} از ${formatNumber(r.free_service_visits ?? 0)}`,
            },
          ]}
          onRowClick={(r) => navigate(`/invoices/${r.id}`)}
          empty="موردی نیست"
        />
      </Card>

      {printing && (
        <TablePrint
          title={`گرانتی و آچارکشی رو به ختم (${formatNumber(days)} روز)`}
          summary={[
            { label: "گرانتی فعال", value: formatNumber(data.warranty_active) },
            { label: "آچارکشی فعال", value: formatNumber(data.free_service_active) },
          ]}
          columns={[
            { header: "فاکتور", cell: (r: any) => r.invoice_no },
            { header: "مالک", cell: (r: any) => r.owner_name ?? "—" },
            { header: "تلفن", cell: (r: any) => r.owner_phone ?? "—" },
            { header: "موترسایکل", cell: (r: any) => `${r.mc_brand ?? ""} ${r.mc_model ?? ""} ${r.mc_chassis_no ?? ""}` },
            { header: "تاریخ ختم", cell: (r: any) => formatDate(r.end_date) },
          ]}
          rows={[...warranty, ...free]}
        />
      )}
    </div>
  );
}
