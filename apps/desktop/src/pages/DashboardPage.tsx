import { Link, useNavigate } from "react-router-dom";
import { AlertTriangle, Battery, Bike, Package, ShieldCheck, ShoppingCart, Wallet, Wrench, Plus } from "lucide-react";
import type { ReactNode } from "react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { addDaysIso, formatDate, formatMoney, formatNumber, relativeTime, todayIso } from "../lib/format";
import { SALE_STATUS } from "../lib/labels";
import { Button, Card, ErrorBox, Kbd, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { BarChart, dailySeries } from "../components/BarChart";

function Stat({ label, value, sub, icon, to, tone = "brand" }: { label: string; value: ReactNode; sub?: ReactNode; icon: ReactNode; to?: string; tone?: "brand" | "amber" | "red" | "slate" }) {
  const tones = { brand: "bg-brand-50 text-brand-700", amber: "bg-amber-50 text-amber-700", red: "bg-red-50 text-red-700", slate: "bg-slate-100 text-slate-600" };
  const body = (
    <div className="flex items-start justify-between rounded-xl border border-slate-200 bg-white p-5 shadow-sm transition hover:shadow-md">
      <div>
        <div className="text-sm text-slate-500">{label}</div>
        <div className="mt-2 text-2xl font-bold text-ink num">{value}</div>
        {sub && <div className="mt-1 text-xs text-slate-500">{sub}</div>}
      </div>
      <div className={`rounded-lg p-2.5 ${tones[tone]}`}>{icon}</div>
    </div>
  );
  return to ? <Link to={to}>{body}</Link> : body;
}

export default function DashboardPage() {
  const { user, can } = useAuth();
  const navigate = useNavigate();
  const { data, error, loading } = useRpc<any>("reports.dashboard");
  if (loading && !data) return <Spinner />;
  const d = data ?? {};
  const from = addDaysIso(todayIso(), -13);
  return (
    <div className="space-y-6">
      <PageHeader
        title={`خوش آمدید، ${user?.full_name ?? ""}`}
        subtitle={formatDate(todayIso())}
        actions={can("sales.create") && (
          <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/sales/new")}>
            فاکتور جدید <Kbd>F2</Kbd>
          </Button>
        )}
      />
      <ErrorBox message={error} />
      {d.sync?.conflicts > 0 && (
        <Link to="/sync" className="flex items-center gap-3 rounded-xl border border-red-200 bg-red-50 p-4 text-sm text-red-700">
          <AlertTriangle className="size-5" /> {formatNumber(d.sync.conflicts)} مورد تعارض همگام‌سازی نیاز به بررسی مدیر دارد.
        </Link>
      )}
      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {d.sales_today !== undefined && <Stat label="فروش امروز" value={formatMoney(d.sales_today)} sub={`${formatNumber(d.sales_today_count)} فاکتور`} icon={<ShoppingCart className="size-5" />} to="/sales" />}
        {d.sales_month !== undefined && <Stat label="فروش این ماه" value={formatMoney(d.sales_month)} sub={`${formatNumber(d.sales_month_count)} فاکتور`} icon={<ShoppingCart className="size-5" />} to="/reports" />}
        {d.receivables !== undefined && <Stat label="مجموع باقی‌داری مشتریان" value={formatMoney(d.receivables)} sub={`دریافت امروز: ${formatMoney(d.payments_today)}`} icon={<Wallet className="size-5" />} to="/payments" tone="amber" />}
        {d.bicycles_in_stock !== undefined && <Stat label="بایسکل موجود" value={formatNumber(d.bicycles_in_stock)} sub={`بتری موجود: ${formatNumber(d.batteries_in_stock)}`} icon={<Bike className="size-5" />} to="/bicycles" tone="slate" />}
        {d.open_services !== undefined && <Stat label="سفارش‌های ترمیم باز" value={formatNumber(d.open_services)} sub={`آماده تحویل: ${formatNumber(d.ready_services)}`} icon={<Wrench className="size-5" />} to="/service" tone="slate" />}
        {d.warranties_expiring !== undefined && <Stat label="گرانتی‌های رو به ختم (۳۰ روز)" value={formatNumber(d.warranties_expiring)} icon={<ShieldCheck className="size-5" />} to="/warranties" tone="slate" />}
        {d.low_stock_products !== undefined && <Stat label="اجناس کم‌موجود" value={formatNumber(d.low_stock_products)} icon={<Package className="size-5" />} to="/products" tone={d.low_stock_products > 0 ? "red" : "slate"} />}
        {d.batteries_in_stock !== undefined && d.bicycles_in_stock === undefined && <Stat label="بتری موجود" value={formatNumber(d.batteries_in_stock)} icon={<Battery className="size-5" />} />}
      </div>
      {d.sales_series && (
        <div className="grid gap-6 xl:grid-cols-3">
          <Card title="فروش ۱۴ روز گذشته" className="xl:col-span-2">
            <BarChart data={dailySeries(d.sales_series, from, 14)} />
          </Card>
          <Card title="آخرین فاکتورها" padded={false}>
            <ul className="divide-y divide-slate-100">
              {(d.recent_sales ?? []).map((s: any) => (
                <li key={s.id}>
                  <Link to={`/sales/${s.id}`} className="flex items-center justify-between px-5 py-3 text-sm hover:bg-slate-50">
                    <div>
                      <div className="font-medium">{s.customer_name}</div>
                      <div className="text-xs text-slate-500"><span className="ltr">{s.invoice_no}</span> · {formatDate(s.sale_date)}</div>
                    </div>
                    <div className="text-end">
                      <div className="font-semibold num">{formatMoney(s.total)}</div>
                      {s.status !== "completed" && <StatusBadge map={SALE_STATUS} value={s.status} />}
                    </div>
                  </Link>
                </li>
              ))}
              {!d.recent_sales?.length && <li className="px-5 py-8 text-center text-sm text-slate-400">هنوز فاکتوری ثبت نشده است</li>}
            </ul>
          </Card>
        </div>
      )}
      {d.sync && (
        <p className="text-xs text-slate-400">
          {d.sync.device.registered ? `آخرین همگام‌سازی با سرور: ${relativeTime(d.sync.last_sync_at)}` : "این کمپیوتر هنوز به سرور مرکزی وصل نشده است؛ همه اطلاعات به صورت محلی و رمزگذاری‌شده ذخیره می‌شود."}
        </p>
      )}
    </div>
  );
}
