import { Link, useNavigate } from "react-router-dom";
import { AlertTriangle, Receipt, ShieldCheck, Users, Wrench, Plus } from "lucide-react";
import type { ReactNode } from "react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { addDaysIso, daysUntil, formatDate, formatMoney, formatNumber, todayIso } from "../lib/format";
import { INVOICE_STATUS } from "../lib/labels";
import { Button, Card, ErrorBox, Kbd, PageHeader, Spinner, StatusBadge } from "../components/ui";
import { DataTable } from "../components/DataTable";
import { BarChart, dailySeries } from "../components/BarChart";

function Stat({
  label,
  value,
  sub,
  icon,
  to,
  tone = "brand",
}: {
  label: string;
  value: ReactNode;
  sub?: ReactNode;
  icon: ReactNode;
  to?: string;
  tone?: "brand" | "amber" | "red" | "slate";
}) {
  const tones = {
    brand: "bg-brand-50 text-brand-700",
    amber: "bg-amber-50 text-amber-700",
    red: "bg-red-50 text-red-700",
    slate: "bg-slate-100 text-slate-600",
  };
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
  const warrantyExpiring = d.expiring?.warranty ?? [];
  const freeExpiring = d.expiring?.free_service ?? [];

  return (
    <div className="space-y-6">
      <PageHeader
        title={`خوش آمدید، ${user?.full_name ?? ""}`}
        subtitle={formatDate(todayIso())}
        actions={
          can("sales.create") && (
            <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/")}>
              فاکتور جدید <Kbd>F2</Kbd>
            </Button>
          )
        }
      />
      <ErrorBox message={error} />

      {d.sync?.conflicts > 0 && (
        <Link to="/sync" className="flex items-center gap-3 rounded-xl border border-red-200 bg-red-50 p-4 text-sm text-red-700">
          <AlertTriangle className="size-5" /> {formatNumber(d.sync.conflicts)} مورد تعارض همگام‌سازی نیاز به بررسی مدیر دارد.
        </Link>
      )}

      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {d.amount_today !== undefined && (
          <Stat
            label="دریافتی امروز"
            value={formatMoney(d.amount_today)}
            sub={`${formatNumber(d.count_today)} فاکتور`}
            icon={<Receipt className="size-5" />}
            to="/invoices"
          />
        )}
        {d.amount_month !== undefined && (
          <Stat
            label="دریافتی این ماه"
            value={formatMoney(d.amount_month)}
            sub={`${formatNumber(d.count_month)} فاکتور`}
            icon={<Receipt className="size-5" />}
            to="/reports"
          />
        )}
        {d.customer_count !== undefined && (
          <Stat label="مشتریان" value={formatNumber(d.customer_count)} icon={<Users className="size-5" />} to="/customers" tone="slate" />
        )}
        {d.visits_month !== undefined && (
          <Stat
            label="مراجعه‌های این ماه"
            value={formatNumber(d.visits_month)}
            icon={<Wrench className="size-5" />}
            tone="slate"
          />
        )}
      </div>

      {d.series && (
        <Card title="دریافتی ۱۴ روز گذشته">
          <BarChart data={dailySeries(d.series, from, 14)} />
        </Card>
      )}

      <div className="grid gap-5 lg:grid-cols-2">
        <Card
          title={
            <span className="flex items-center gap-2">
              <ShieldCheck className="size-4.5 text-amber-600" /> گرانتی‌های رو به ختم (۳۰ روز)
            </span>
          }
        >
          <ExpiringList rows={warrantyExpiring} navigate={navigate} />
        </Card>
        <Card
          title={
            <span className="flex items-center gap-2">
              <Wrench className="size-4.5 text-amber-600" /> آچارکشی رایگان رو به ختم (۳۰ روز)
            </span>
          }
        >
          <ExpiringList rows={freeExpiring} navigate={navigate} showVisits />
        </Card>
      </div>

      {d.recent && (
        <Card title="آخرین فاکتورها">
          <DataTable
            rows={d.recent}
            onRowClick={(r: any) => navigate(`/invoices/${r.id}`)}
            empty="فاکتوری ثبت نشده"
            columns={[
              { key: "invoice_no", header: "شماره", render: (r: any) => <span className="ltr">{r.invoice_no}</span> },
              { key: "sale_date", header: "تاریخ", render: (r: any) => formatDate(r.sale_date) },
              { key: "owner_name", header: "مالک", render: (r: any) => r.owner_name ?? "—" },
              {
                key: "mc",
                header: "موترسایکل",
                render: (r: any) => (
                  <>
                    {r.mc_brand} {r.mc_model}
                  </>
                ),
              },
              { key: "amount", header: "مبلغ", align: "end", render: (r: any) => formatMoney(r.amount) },
              { key: "status", header: "وضعیت", render: (r: any) => <StatusBadge map={INVOICE_STATUS} value={r.status} /> },
            ]}
          />
        </Card>
      )}
    </div>
  );
}

/** Whoever can still be served for free, soonest first. */
function ExpiringList({
  rows,
  navigate,
  showVisits,
}: {
  rows: any[];
  navigate: (to: string) => void;
  showVisits?: boolean;
}) {
  if (!rows.length) return <p className="py-6 text-center text-sm text-slate-400">در ۳۰ روز آینده موردی ختم نمی‌شود</p>;
  return (
    <ul className="divide-y divide-slate-100">
      {rows.slice(0, 8).map((r) => {
        const days = daysUntil(r.end_date);
        return (
          <li key={`${r.id}-${r.end_date}`}>
            <button onClick={() => navigate(`/invoices/${r.id}`)} className="flex w-full items-center justify-between gap-3 py-2.5 text-start hover:bg-slate-50">
              <span className="min-w-0">
                <span className="block truncate text-sm font-medium">{r.owner_name ?? "—"}</span>
                <span className="block truncate text-xs text-slate-500">
                  {r.mc_brand} {r.mc_model}
                  {r.mc_chassis_no && <span className="ms-2 ltr">{r.mc_chassis_no}</span>}
                  {showVisits && r.free_service_visits != null && (
                    <span className="ms-2">
                      ({formatNumber(r.free_used ?? 0)} از {formatNumber(r.free_service_visits)} استفاده شده)
                    </span>
                  )}
                </span>
              </span>
              <span className="shrink-0 text-end">
                <span className="block text-sm font-semibold text-amber-700">{formatDate(r.end_date)}</span>
                <span className="block text-xs text-slate-500">
                  {days >= 0 ? `${formatNumber(days)} روز باقی` : "ختم شده"}
                </span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
