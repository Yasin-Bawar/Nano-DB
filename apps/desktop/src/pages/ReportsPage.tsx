import { useEffect, useState, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import { Printer } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { useRpc } from "../lib/hooks";
import { daysUntil, formatDate, formatMoney, formatNumber, isoToJalali, todayIso } from "../lib/format";
import { DARI_MONTHS } from "../lib/jalali";
import { BATTERY_STATUS, BICYCLE_STATUS, ITEM_TYPES, SERVICE_STATUS } from "../lib/labels";
import { BarChart, dailySeries, type BarDatum } from "../components/BarChart";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { HBarList } from "../components/HBarList";
import { Button, Card, ErrorBox, PageHeader, Select, Spinner, StatusBadge, Tabs } from "../components/ui";
import { TablePrint } from "../print/TablePrint";
import { printNow } from "../print/PrintArea";

type Tab = "sales" | "receivables" | "inventory" | "warranties" | "service";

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

function SalesReport({ range, printing }: { range: Range; printing: boolean }) {
  const { can } = useAuth();
  const { data, loading, error } = useRpc<any>("reports.sales", { from: range.from, to: range.to });
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error} />;
  const s = data.summary;
  return (
    <div className="space-y-4">
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Kpi label="فروش خالص" value={formatMoney(s.total)} sub={`${formatNumber(s.count)} فاکتور — ${formatNumber(data.voided_count)} باطل`} />
        <Kpi label="تخفیف داده شده" value={formatMoney(s.discount)} sub={`جمع قبل از تخفیف: ${formatMoney(s.subtotal)}`} />
        <Kpi label="پول دریافت شده" value={formatMoney(data.payments_received)} sub="همه پرداخت‌های این بازه" />
        {can("inventory.view_cost") && data.gross_profit !== undefined
          ? <Kpi label="مفاد ناخالص" value={formatMoney(data.gross_profit)} sub={`قیمت تمام شده: ${formatMoney(data.cost_of_goods)}`} />
          : <Kpi label="میانگین هر فاکتور" value={formatMoney(s.count ? Math.round(s.total / s.count) : 0)} />}
      </div>
      <Card title={`فروش ${spanDays(data.from, data.to) <= 62 ? "روزانه" : "ماهانه"} (${formatDate(data.from)} تا ${formatDate(data.to)})`}>
        <BarChart data={seriesFor(data.by_day, data.from, data.to)} />
      </Card>
      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="بر اساس نوع جنس"><HBarList rows={data.by_type.map((r: any) => ({ label: ITEM_TYPES[r.item_type] ?? r.item_type, value: r.total, sub: `${formatNumber(r.quantity)} عدد` }))} /></Card>
        <Card title="بر اساس فروشنده"><HBarList rows={data.by_seller.map((r: any) => ({ label: r.seller, value: r.total, sub: `${formatNumber(r.count)} فاکتور` }))} /></Card>
        <Card title="پرفروش‌ترین مدل‌های بایسکل"><HBarList money={false} rows={data.top_models.map((r: any) => ({ label: r.model, value: r.count, sub: formatMoney(r.total) }))} /></Card>
      </div>
      {printing && (
        <TablePrint title="گزارش فروش" subtitle={`${formatDate(data.from)} تا ${formatDate(data.to)}`}
          summary={[
            { label: "فروش خالص", value: formatMoney(s.total) }, { label: "تعداد فاکتور", value: formatNumber(s.count) },
            { label: "تخفیف", value: formatMoney(s.discount) }, { label: "دریافتی", value: formatMoney(data.payments_received) },
            ...(data.gross_profit !== undefined ? [{ label: "مفاد ناخالص", value: formatMoney(data.gross_profit) }] : []),
          ]}
          columns={[{ header: "تاریخ", cell: (r) => formatDate(r.date) }, { header: "تعداد فاکتور", cell: (r) => formatNumber(r.count) }, { header: "مبلغ", cell: (r) => formatMoney(r.total) }]}
          rows={data.by_day} />
      )}
    </div>
  );
}

function ReceivablesReport({ printing }: { printing: boolean }) {
  const nav = useNavigate();
  const { data, loading, error } = useRpc<any>("reports.receivables");
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error} />;
  const cols = [
    { key: "full_name", header: "مشتری", render: (r: any) => <span className="font-medium">{r.full_name}</span> },
    { key: "phone", header: "تلفن", render: (r: any) => <span className="ltr">{r.phone}</span> },
    { key: "total_sales", header: "مجموع خرید", align: "end" as const, render: (r: any) => formatMoney(r.total_sales) },
    { key: "total_paid", header: "پرداخت شده", align: "end" as const, render: (r: any) => formatMoney(r.total_paid) },
    { key: "balance", header: "باقی‌مانده", align: "end" as const, render: (r: any) => <b className="text-red-600">{formatMoney(r.balance)}</b> },
    { key: "last_sale_date", header: "آخرین خرید", render: (r: any) => formatDate(r.last_sale_date) },
    { key: "last_payment_date", header: "آخرین پرداخت", render: (r: any) => {
      const d = r.last_payment_date ? -daysUntil(r.last_payment_date) : null;
      return <span className={d === null || d > 60 ? "text-amber-700" : ""}>{formatDate(r.last_payment_date)}</span>;
    } },
  ];
  return (
    <div className="space-y-4">
      <div className="grid gap-3 sm:grid-cols-2">
        <Kpi label="مجموع باقی‌داری" value={formatMoney(data.total)} />
        <Kpi label="تعداد مشتریان بدهکار" value={formatNumber(data.rows.length)} />
      </div>
      <Card padded={false}><DataTable rows={data.rows} columns={cols} onRowClick={(r) => nav(`/customers/${r.id}`)} empty="هیچ مشتری باقی‌داری ندارد" /></Card>
      {printing && <TablePrint title="گزارش باقی‌داری مشتریان" summary={[{ label: "مجموع", value: formatMoney(data.total) }]}
        columns={[
          { header: "مشتری", cell: (r) => r.full_name }, { header: "تلفن", cell: (r) => <span className="ltr">{r.phone}</span> },
          { header: "مجموع خرید", cell: (r) => formatMoney(r.total_sales) }, { header: "پرداخت شده", cell: (r) => formatMoney(r.total_paid) },
          { header: "باقی‌مانده", cell: (r) => formatMoney(r.balance) }, { header: "آخرین پرداخت", cell: (r) => formatDate(r.last_payment_date) },
        ]} rows={data.rows} />}
    </div>
  );
}

function InventoryReport({ printing }: { printing: boolean }) {
  const { can } = useAuth();
  const { data, loading, error } = useRpc<any>("reports.inventory");
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error} />;
  const low = data.products.filter((p: any) => p.stock <= (p.min_stock ?? 0));
  return (
    <div className="space-y-4">
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Kpi label="ارزش فروش موجودی" value={formatMoney(data.stock_sale_value)} />
        {can("inventory.view_cost") && <Kpi label="ارزش خرید موجودی" value={formatMoney(data.stock_cost_value)} />}
        <Kpi label="اقلام کم‌موجود" value={formatNumber(low.length)} />
      </div>
      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="بایسکل‌ها بر اساس وضعیت">
          <ul className="space-y-2 text-sm">{data.bicycles_by_status.map((r: any) => <li key={r.status} className="flex justify-between"><StatusBadge map={BICYCLE_STATUS} value={r.status} /><b>{formatNumber(r.count)}</b></li>)}</ul>
        </Card>
        <Card title="بتری‌ها بر اساس وضعیت">
          <ul className="space-y-2 text-sm">{data.batteries_by_status.map((r: any) => <li key={r.status} className="flex justify-between"><StatusBadge map={BATTERY_STATUS} value={r.status} /><b>{formatNumber(r.count)}</b></li>)}</ul>
        </Card>
        <Card title="بایسکل‌های موجود بر اساس مدل"><HBarList money={false} rows={data.bicycles_by_model.map((r: any) => ({ label: r.model, value: r.count, sub: formatMoney(r.sale_value) }))} /></Card>
      </div>
      <Card title="پرزه‌جات و لوازم" padded={false}>
        <DataTable rows={data.products} rowClassName={(r) => (r.stock <= (r.min_stock ?? 0) ? "bg-red-50/50" : undefined)} columns={[
          { key: "sku", header: "کد", render: (r) => <span className="ltr text-xs">{r.sku ?? ""}</span> },
          { key: "name", header: "نام" },
          { key: "category", header: "دسته" },
          { key: "stock", header: "موجودی", align: "end", render: (r) => <b className={r.stock <= (r.min_stock ?? 0) ? "text-red-600" : ""}>{formatNumber(r.stock)} {r.unit ?? ""}</b> },
          { key: "min_stock", header: "حداقل", align: "end", render: (r) => formatNumber(r.min_stock) },
          ...(can("inventory.view_cost") ? [{ key: "purchase_price", header: "قیمت خرید", align: "end" as const, render: (r: any) => formatMoney(r.purchase_price) }] : []),
          { key: "sale_price", header: "قیمت فروش", align: "end", render: (r) => formatMoney(r.sale_price) },
        ]} />
      </Card>
      {printing && <TablePrint title="گزارش موجودی پرزه‌جات و لوازم" summary={[{ label: "ارزش فروش کل موجودی", value: formatMoney(data.stock_sale_value) }]}
        columns={[
          { header: "کد", cell: (r) => <span className="ltr">{r.sku ?? ""}</span> }, { header: "نام", cell: (r) => r.name },
          { header: "موجودی", cell: (r) => `${formatNumber(r.stock)} ${r.unit ?? ""}` }, { header: "حداقل", cell: (r) => formatNumber(r.min_stock) },
          { header: "قیمت فروش", cell: (r) => formatMoney(r.sale_price) },
        ]} rows={data.products} />}
    </div>
  );
}

function WarrantyReport({ printing }: { printing: boolean }) {
  const nav = useNavigate();
  const [days, setDays] = useState(30);
  const { data, loading, error } = useRpc<any>("reports.warranties", { days });
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error} />;
  return (
    <div className="space-y-4">
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Kpi label="گرانتی فعال" value={formatNumber(data.active)} />
        <Kpi label="ختم شده" value={formatNumber(data.expired)} />
        <Kpi label="باطل شده" value={formatNumber(data.voided)} />
        <Kpi label="ادعاهای گرانتی (سرویس)" value={formatNumber(data.claims)} />
      </div>
      <Card title="گرانتی‌های رو به ختم" actions={
        <Select value={days} onChange={(e) => setDays(Number(e.target.value))} className="w-40">
          {[7, 30, 60, 90, 180].map((d) => <option key={d} value={d}>{formatNumber(d)} روز آینده</option>)}
        </Select>} padded={false}>
        <DataTable rows={data.expiring} onRowClick={(r) => nav(`/warranties/${r.id}`)} empty="گرانتی رو به ختمی نیست" columns={[
          { key: "warranty_no", header: "شماره", render: (r) => <span className="ltr">{r.warranty_no}</span> },
          { key: "item_type", header: "نوع", render: (r) => ITEM_TYPES[r.item_type] },
          { key: "serial", header: "سریال", render: (r) => <span className="ltr text-xs">{r.serial}</span> },
          { key: "customer_name", header: "مشتری" },
          { key: "customer_phone", header: "تلفن", render: (r) => <span className="ltr">{r.customer_phone}</span> },
          { key: "end_date", header: "ختم", render: (r) => <>{formatDate(r.end_date)} <span className="text-xs text-slate-500">({formatNumber(daysUntil(r.end_date))} روز)</span></> },
        ]} />
      </Card>
      {printing && <TablePrint title={`گرانتی‌های رو به ختم (${formatNumber(days)} روز آینده)`}
        columns={[
          { header: "شماره", cell: (r) => <span className="ltr">{r.warranty_no}</span> }, { header: "سریال", cell: (r) => <span className="ltr">{r.serial}</span> },
          { header: "مشتری", cell: (r) => r.customer_name }, { header: "تلفن", cell: (r) => <span className="ltr">{r.customer_phone}</span> },
          { header: "ختم", cell: (r) => formatDate(r.end_date) },
        ]} rows={data.expiring} />}
    </div>
  );
}

function ServiceReport({ range }: { range: Range }) {
  const { data, loading, error } = useRpc<any>("reports.service", { from: range.from, to: range.to });
  if (loading && !data) return <Spinner />;
  if (error || !data) return <ErrorBox message={error} />;
  const s = data.summary;
  return (
    <div className="space-y-4">
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Kpi label="سفارش‌های دریافت شده" value={formatNumber(s.count)} />
        <Kpi label="درآمد سرویس (تحویل شده)" value={formatMoney(s.revenue)} />
        <Kpi label="ادعای گرانتی" value={formatNumber(s.warranty_claims)} />
        <Kpi label="میانگین زمان ترمیم" value={s.avg_days === null ? "—" : `${formatNumber(Math.round(s.avg_days * 10) / 10)} روز`} />
      </div>
      <div className="grid gap-4 lg:grid-cols-2">
        <Card title="بر اساس وضعیت">
          <ul className="space-y-2 text-sm">{data.by_status.map((r: any) => <li key={r.status} className="flex justify-between"><StatusBadge map={SERVICE_STATUS} value={r.status} /><b>{formatNumber(r.count)}</b></li>)}</ul>
        </Card>
        <Card title="بر اساس تخنیکار"><HBarList money={false} rows={data.by_technician.map((r: any) => ({ label: r.technician, value: r.count, sub: formatMoney(r.total) }))} /></Card>
      </div>
    </div>
  );
}

export default function ReportsPage() {
  const [tab, setTab] = useState<Tab>("sales");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const [printing, setPrinting] = useState(false);
  useEffect(() => {
    const after = () => setPrinting(false);
    window.addEventListener("afterprint", after);
    return () => window.removeEventListener("afterprint", after);
  }, []);
  const ranged = tab === "sales" || tab === "service";
  const effective: Range = preset === "all" ? { from: "2000-01-01", to: todayIso() } : range;
  return (
    <div>
      <PageHeader title="گزارش‌ها" subtitle="همه گزارش‌ها از دیتابیس محلی محاسبه می‌شوند و شامل تغییرات همگام‌شده از کمپیوترهای دیگر هستند."
        actions={tab !== "service" && <Button icon={<Printer className="size-4" />} onClick={() => { setPrinting(true); printNow(); }}>چاپ گزارش</Button>} />
      <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <Tabs value={tab} onChange={setTab} tabs={[
          { value: "sales", label: "فروش" },
          { value: "receivables", label: "باقی‌داری مشتریان" },
          { value: "inventory", label: "موجودی گدام" },
          { value: "warranties", label: "گرانتی" },
          { value: "service", label: "سرویس و ترمیم" },
        ]} />
        {ranged && <DateRangeFilter preset={preset} range={range} onChange={(p, r) => { setPreset(p); setRange(r); }} />}
      </div>
      {tab === "sales" && <SalesReport range={effective} printing={printing} />}
      {tab === "receivables" && <ReceivablesReport printing={printing} />}
      {tab === "inventory" && <InventoryReport printing={printing} />}
      {tab === "warranties" && <WarrantyReport printing={printing} />}
      {tab === "service" && <ServiceReport range={effective} />}
    </div>
  );
}
