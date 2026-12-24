import { Link } from "react-router-dom";
import {
  AlertTriangle, ArrowLeftRight, Boxes, ClipboardList, Cloud, CloudOff, Factory, HandCoins, Package,
  PackageX, Receipt, ShoppingBag, ShoppingCart, Truck, Wallet,
} from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { faDigits, formatDate, formatMoney, formatNumber, relativeTime } from "../lib/format";
import { DOC_KINDS, LOCATION_KINDS, PURCHASE_STATUS, UNITS } from "../lib/labels";
import { Badge, Card, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge } from "../components/ui";
import type { SyncStatus } from "../layout/AppLayout";
import type { AppStatus } from "../App";

function Tile({
  to,
  icon: Icon,
  label,
  value,
  hint,
  tone = "slate",
}: {
  to: string;
  icon: React.ElementType;
  label: string;
  value: string;
  hint?: string;
  tone?: "slate" | "amber" | "red" | "brand";
}) {
  const tones = {
    slate: "text-slate-400",
    amber: "text-amber-600",
    red: "text-red-600",
    brand: "text-brand-600",
  };
  return (
    <Link
      to={to}
      className="rounded-xl border border-slate-200 bg-white p-4 shadow-sm transition hover:border-brand-300 hover:shadow"
    >
      <div className="flex items-center gap-2 text-sm text-slate-500">
        <Icon className={`size-4 ${tones[tone]}`} />
        {label}
      </div>
      <div className="num mt-1 text-2xl font-bold text-ink">{value}</div>
      {hint && <div className="mt-0.5 text-xs text-slate-400">{hint}</div>}
    </Link>
  );
}

/**
 * The store keeper's first screen: what is on the shelves, what needs
 * ordering, what happened lately, and whether this computer is talking to the
 * server.
 */
export default function StockDashboardPage() {
  const { can } = useAuth();
  const app = useRpc<AppStatus & { schema_version: number }>("app.status");
  const sync = useRpc<SyncStatus & { pending_rows: number; conflicts: number }>("sync.status");
  const d = useRpc<any>("stock_reports.dashboard");

  if (!app.data || !sync.data || !d.data) return <Spinner label="در حال خواندن وضعیت..." />;

  const s = sync.data;
  const registered = s.device.registered;
  const offline = registered && s.online === false;
  const stock = d.data;

  return (
    <div>
      <PageHeader title="داشبورد" subtitle={app.data.store_name} />
      <ErrorBox message={d.error ?? sync.error} />

      {/* What is waiting on a person. Said before the figures, because a
          request nobody notices is a shop waiting on a warehouse. */}
      <div className="mb-4 space-y-2">
        {can("stock.approve") && stock.pending_requests > 0 && (
          <Link
            to="/transfers"
            className="flex items-center gap-3 rounded-xl border border-amber-200 bg-amber-50 p-4 text-sm text-amber-900 hover:border-amber-300"
          >
            <Truck className="size-5 shrink-0" />
            <span className="flex-1">
              <span className="num font-bold">{faDigits(stock.pending_requests)}</span> درخواست ارسال به فروشگاه در
              انتظار تأیید شماست
            </span>
          </Link>
        )}
        {can("stock.move") && stock.approved_requests > 0 && (
          <Link
            to="/transfers"
            className="flex items-center gap-3 rounded-xl border border-brand-200 bg-brand-50 p-4 text-sm text-brand-900 hover:border-brand-300"
          >
            <Truck className="size-5 shrink-0" />
            <span className="flex-1">
              <span className="num font-bold">{faDigits(stock.approved_requests)}</span> درخواست تأیید شده و آماده ارسال
              است
            </span>
          </Link>
        )}
        {!stock.production_today && (
          <Link
            to="/production"
            className="flex items-center gap-3 rounded-xl border border-slate-200 bg-white p-4 text-sm text-slate-700 hover:border-brand-300"
          >
            <Factory className="size-5 shrink-0 text-slate-400" />
            <span className="flex-1">گزارش تولید امروز هنوز ثبت نشده است.</span>
          </Link>
        )}
      </div>

      <div className="mb-4 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <Tile to="/parts" icon={Package} label="تعداد قطعات" value={formatNumber(stock.part_count)} tone="brand" />
        <Tile
          to="/stock"
          icon={Boxes}
          label="موجودی کل"
          value={formatNumber(stock.total_qty)}
          hint="انبار و فروشگاه با هم"
        />
        <Tile
          to="/stock"
          icon={AlertTriangle}
          label="موجودی کم"
          value={formatNumber(stock.low_stock)}
          hint="به حد اقل رسیده"
          tone="amber"
        />
        <Tile
          to="/stock"
          icon={PackageX}
          label="تمام شده"
          value={formatNumber(stock.out_of_stock)}
          hint="چیزی باقی نمانده"
          tone="red"
        />
        <Tile
          to="/production"
          icon={Factory}
          label="موترسایکل این ماه"
          value={formatNumber(stock.built_this_month ?? 0)}
          hint={stock.production_today ? `امروز ${faDigits(stock.production_today.motorcycles_built)}` : "امروز ثبت نشده"}
          tone="brand"
        />
        {can("parts_sales.view") && (
          <Tile
            to="/sales"
            icon={ShoppingBag}
            label="فروش امروز"
            value={formatMoney(stock.sales_today?.revenue ?? 0)}
            hint={`${faDigits(stock.sales_today?.count ?? 0)} فروش`}
          />
        )}
      </div>

      {/* The money tiles. `money` is null unless the person may see the
          margins, so the store keeper gets the stock dashboard without them
          rather than a page he is refused. */}
      {stock.money && (
        <div className="mb-4 grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
          <Tile
            to="/reports"
            icon={Wallet}
            label="ارزش موجودی"
            value={formatMoney(stock.money.stock_value)}
            hint={
              stock.money.unpriced_parts > 0
                ? `${faDigits(stock.money.unpriced_parts)} قطعه بدون قیمت خرید`
                : "به قیمت میانگین خرید"
            }
            tone="brand"
          />
          <Tile
            to="/accounting"
            icon={HandCoins}
            label="طلب از مشتریان"
            value={formatMoney(stock.money.receivable)}
            hint="نسیه‌های پرداخت‌نشده"
            tone={stock.money.receivable > 0 ? "amber" : undefined}
          />
          <Tile
            to="/accounting"
            icon={Wallet}
            label="قرض به تأمین‌کنندگان"
            value={formatMoney(stock.money.payable)}
            hint="جنس رسیدشده و پرداخت‌نشده"
            tone={stock.money.payable > 0 ? "amber" : undefined}
          />
          <Tile
            to="/expenses"
            icon={Receipt}
            label="مصارف این ماه"
            value={formatMoney(stock.money.expenses_this_month)}
            hint={`فروش این ماه ${formatMoney(stock.money.revenue_this_month)}`}
          />
        </div>
      )}

      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="موجودی هر محل">
          {stock.by_location.map((l: any) => (
            <InfoRow key={l.id} label={`${l.name} (${LOCATION_KINDS[l.kind] ?? l.kind})`}>
              <span className="num font-semibold">{faDigits(l.qty)}</span>
            </InfoRow>
          ))}
          {stock.open_counts > 0 && (
            <Link to="/counts" className="mt-3 flex items-center gap-2 rounded-lg bg-amber-50 p-3 text-sm text-amber-800">
              <ClipboardList className="size-4 shrink-0" />
              {faDigits(stock.open_counts)} شمارش باز دارید
            </Link>
          )}
          {/* Says plainly why the figures can be trusted. */}
          <p className="mt-3 text-xs leading-6 text-slate-500">
            همه ارقام از جمع حرکات دفتر انبار محاسبه می‌شود؛ هیچ موجودی‌ای بدون یک حرکت ثبت‌شده تغییر نمی‌کند.
          </p>
        </Card>

        <Card
          title={
            <span className="flex items-center gap-2">
              <AlertTriangle className="size-5 text-amber-600" />
              نیاز به سفارش
            </span>
          }
        >
          {stock.low_stock_parts.length === 0 ? (
            <p className="text-sm text-slate-500">همه قطعات بالای حد اقل موجودی هستند.</p>
          ) : (
            <ul className="divide-y divide-slate-100">
              {stock.low_stock_parts.map((p: any) => (
                <li key={p.id} className="flex items-center gap-2 py-2 text-sm">
                  <Link to={`/parts/${p.id}`} className="min-w-0 flex-1 truncate font-medium text-brand-700 hover:underline">
                    {p.name_fa}
                  </Link>
                  <span className="num text-xs text-slate-500">
                    {faDigits(p.on_hand)} / {faDigits(p.min_stock)} {UNITS[p.unit] ?? ""}
                  </span>
                  {p.on_hand <= 0 && <Badge tone="red">تمام</Badge>}
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card
          title={
            <span className="flex items-center gap-2">
              {offline || !registered ? <CloudOff className="size-5 text-amber-600" /> : <Cloud className="size-5 text-brand-600" />}
              وضعیت سیستم
            </span>
          }
        >
          <InfoRow label="پایگاه داده">
            <span className="text-emerald-700">باز و رمزگذاری‌شده</span>
          </InfoRow>
          <InfoRow label="همگام‌سازی">
            {!registered ? (
              <span className="text-slate-600">حالت محلی</span>
            ) : offline ? (
              <span className="text-amber-700">آفلاین</span>
            ) : (
              <span className="text-emerald-700">متصل</span>
            )}
          </InfoRow>
          <InfoRow label="آخرین همگام‌سازی">{s.last_sync_at ? relativeTime(s.last_sync_at) : "هیچ‌وقت"}</InfoRow>
          <InfoRow label="در انتظار ارسال">
            {s.pending_groups === 0 ? "چیزی در صف نیست" : `${faDigits(s.pending_groups)} تغییر`}
          </InfoRow>
          <InfoRow label="تعارض‌ها">
            {s.conflicts === 0 ? (
              "ندارد"
            ) : (
              <Link to="/sync" className="text-red-700 hover:underline">
                {faDigits(s.conflicts)} مورد
              </Link>
            )}
          </InfoRow>
          <InfoRow label="این کمپیوتر">
            {s.device.name} · <span className="ltr">{s.device.code}</span>
          </InfoRow>
          <InfoRow label="نسخه">
            <span className="ltr">{app.data.version}</span>
          </InfoRow>
        </Card>

        <Card
          title={
            <span className="flex items-center gap-2">
              <ArrowLeftRight className="size-5 text-brand-600" />
              آخرین حرکات
            </span>
          }
          className="lg:col-span-2"
        >
          {stock.recent_movements.length === 0 ? (
            <p className="text-sm text-slate-500">هنوز حرکتی ثبت نشده است.</p>
          ) : (
            <ul className="divide-y divide-slate-100">
              {stock.recent_movements.map((m: any, i: number) => (
                <li key={`${m.doc_id}-${i}`} className="flex items-center gap-3 py-2 text-sm">
                  <StatusBadge map={DOC_KINDS} value={m.kind} />
                  <Link to={`/parts/`} className="min-w-0 flex-1 truncate">
                    <span className="font-medium">{m.part_name}</span>
                    {m.worker_name && <span className="text-slate-500"> — {m.worker_name}</span>}
                  </Link>
                  <span className="num text-xs text-emerald-700">+{faDigits(m.qty_delta)}</span>
                  <span className="text-xs text-slate-400">{m.location_name}</span>
                  <Link to={`/movements/${m.doc_id}`} className="ltr text-xs text-brand-700 hover:underline">
                    {m.doc_no}
                  </Link>
                </li>
              ))}
            </ul>
          )}
        </Card>

        <Card
          title={
            <span className="flex items-center gap-2">
              <ShoppingCart className="size-5 text-brand-600" />
              آخرین خریدها
            </span>
          }
        >
          {stock.recent_purchases.length === 0 ? (
            <p className="text-sm text-slate-500">خریدی ثبت نشده است.</p>
          ) : (
            <ul className="divide-y divide-slate-100">
              {stock.recent_purchases.map((p: any) => (
                <li key={p.id} className="py-2 text-sm">
                  <div className="flex items-center gap-2">
                    <Link to={`/purchases/${p.id}`} className="ltr font-medium text-brand-700 hover:underline">
                      {p.doc_no}
                    </Link>
                    <StatusBadge map={PURCHASE_STATUS} value={p.status} />
                    <span className="ms-auto text-xs">{formatMoney(p.total)}</span>
                  </div>
                  <div className="mt-0.5 text-xs text-slate-500">
                    {p.supplier_name ?? "—"} · {formatDate(p.purchase_date)}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>
    </div>
  );
}
