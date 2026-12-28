import { useState } from "react";
import { AlertTriangle, Printer } from "lucide-react";
import { Link } from "react-router-dom";
import { useRpc } from "../lib/hooks";
import { faDigits, formatDate, formatMoney, todayIso } from "../lib/format";
import { CUSTOMER_KINDS, EXPENSE_CATEGORIES } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { BarChart } from "../components/BarChart";
import { HBarList } from "../components/HBarList";
import { DateRangeFilter, presetRange } from "../components/DateRange";
import { DateInput } from "../components/inputs";
import { Card, ErrorBox, InfoRow, PageHeader, Spinner, Tabs } from "../components/ui";
import { Button } from "../components/ui";

type Tab = "profit" | "daily" | "monthly" | "receivables" | "payables";

/**
 * The money side of the business: real profit, the day's figures, the month by
 * month shape of the trade, and who owes what.
 *
 * Every page here is behind `accounting.view`, which the store keeper and the
 * counter clerk do not hold by default: what the shop earns on a part is the
 * owner's business.
 */
export default function AccountingPage() {
  const [tab, setTab] = useState<Tab>("profit");
  return (
    <div>
      <PageHeader title="حسابداری" subtitle="سود واقعی، گزارش روزانه و ماهانه، بدهکاری‌ها" />
      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { value: "profit", label: "سود و زیان" },
          { value: "daily", label: "گزارش روزانه" },
          { value: "monthly", label: "گزارش ماهانه" },
          { value: "receivables", label: "طلب از مشتریان" },
          { value: "payables", label: "قرض به تأمین‌کنندگان" },
        ]}
      />
      {tab === "profit" && <ProfitTab />}
      {tab === "daily" && <DailyTab />}
      {tab === "monthly" && <MonthlyTab />}
      {tab === "receivables" && <ReceivablesTab />}
      {tab === "payables" && <PayablesTab />}
    </div>
  );
}

/** A figure with its meaning underneath, because «سود» alone means four things. */
function Stat({ label, value, hint, tone }: { label: string; value: number; hint?: string; tone?: "good" | "bad" | "plain" }) {
  const color =
    tone === "good" ? "text-emerald-700" : tone === "bad" ? "text-amber-700" : "text-slate-800";
  return (
    <Card>
      <div className="text-sm text-slate-500">{label}</div>
      <div className={`num text-2xl font-bold ${color}`}>{formatMoney(value)}</div>
      {hint && <div className="mt-1 text-xs text-slate-500">{hint}</div>}
    </Card>
  );
}

/**
 * Where a report rests on a part whose purchase price was never recorded, say
 * so. A profit figure that quietly treats stock as free is worse than one that
 * admits what it is missing.
 */
function UnpricedWarning({ rows }: { rows: { id: string; name_fa: string; sku?: string | null; qty: number }[] }) {
  if (!rows.length) return null;
  return (
    <Card className="border-amber-200 bg-amber-50">
      <div className="flex items-start gap-3">
        <AlertTriangle className="mt-0.5 size-5 shrink-0 text-amber-600" />
        <div className="text-sm text-amber-900">
          <p className="font-medium">
            قیمت خرید {faDigits(rows.length)} قطعه ثبت نشده است، پس سود بالا از واقعیت بیشتر است.
          </p>
          <p className="mt-1">
            {rows
              .slice(0, 6)
              .map((r) => r.name_fa)
              .join("، ")}
            {rows.length > 6 ? " و ..." : ""}
          </p>
          <p className="mt-1 text-xs">
            برای درست شدن رقم، رسید خرید این قطعات را با قیمت ثبت کنید.
          </p>
        </div>
      </div>
    </Card>
  );
}

function ProfitTab() {
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState(presetRange("30"));
  const { data, loading, error } = useRpc<any>("accounting.profit", { from: range.from, to: range.to });

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(p, r) => {
            setPreset(p);
            setRange(r);
          }}
        />
        <Button icon={<Printer className="size-4" />} onClick={() => window.print()}>
          چاپ
        </Button>
      </div>
      <ErrorBox message={error} />
      {loading ? (
        <Spinner />
      ) : data ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Stat label="فروش" value={data.revenue} hint={`${faDigits(data.sale_count)} فروش`} />
            <Stat label="قیمت تمام‌شده جنس فروخته‌شده" value={data.cost_of_goods} tone="bad" />
            <Stat label="سود ناخالص" value={data.gross_profit} tone="good" hint="فروش منهای قیمت جنس" />
            <Stat
              label="سود خالص"
              value={data.net_profit}
              tone={data.net_profit >= 0 ? "good" : "bad"}
              hint="سود ناخالص منهای مصارف"
            />
          </div>
          <UnpricedWarning rows={data.unpriced_parts ?? []} />
          <div className="grid gap-4 lg:grid-cols-2">
            <Card title="مصارف به تفکیک نوع">
              <HBarList
                money
                rows={(data.expenses_by_category ?? []).map((c: any) => ({
                  label: EXPENSE_CATEGORIES[c.category] ?? c.category,
                  value: c.amount,
                }))}
              />
            </Card>
            <Card title="خلاصه">
              <InfoRow label="فروش">{formatMoney(data.revenue)}</InfoRow>
              <InfoRow label="تخفیف داده‌شده">{formatMoney(data.discount ?? 0)}</InfoRow>
              <InfoRow label="دریافت شده سر فروش">{formatMoney(data.collected ?? 0)}</InfoRow>
              <InfoRow label="قیمت جنس فروخته‌شده">{formatMoney(data.cost_of_goods)}</InfoRow>
              <InfoRow label="مصارف">{formatMoney(data.expenses)}</InfoRow>
              <InfoRow label="سود خالص">
                <span className="num font-bold">{formatMoney(data.net_profit)}</span>
              </InfoRow>
            </Card>
          </div>
        </>
      ) : null}
    </div>
  );
}

function DailyTab() {
  const [date, setDate] = useState<string | null>(todayIso());
  const { data, loading, error } = useRpc<any>("accounting.daily", { date }, !!date);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="w-48">
          <DateInput value={date} onChange={setDate} />
        </div>
        <Button icon={<Printer className="size-4" />} onClick={() => window.print()}>
          چاپ
        </Button>
      </div>
      <ErrorBox message={error} />
      {loading ? (
        <Spinner />
      ) : data ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Stat
              label="فروش امروز"
              value={data.sales?.revenue ?? 0}
              hint={`${faDigits(data.sales?.sale_count ?? 0)} فروش`}
            />
            <Stat label="نقد گرفته‌شده" value={data.sales?.collected ?? 0} tone="good" />
            <Stat label="نسیه رفته" value={data.sales?.on_credit ?? 0} tone="bad" />
            <Stat
              label="سود خالص امروز"
              value={data.net_profit ?? 0}
              tone={(data.net_profit ?? 0) >= 0 ? "good" : "bad"}
            />
          </div>
          <UnpricedWarning rows={data.unpriced_parts ?? []} />
          <div className="grid gap-4 lg:grid-cols-2">
            <Card title="صندوق">
              <InfoRow label="نقد سر فروش">{formatMoney(data.sales?.collected ?? 0)}</InfoRow>
              <InfoRow label="دریافت از مشتریان">{formatMoney(data.payments?.received ?? 0)}</InfoRow>
              <InfoRow label="پرداخت به تأمین‌کنندگان">− {formatMoney(data.payments?.paid ?? 0)}</InfoRow>
              <InfoRow label="مصارف">− {formatMoney(data.expenses?.total ?? 0)}</InfoRow>
              <InfoRow label="باقی در صندوق">
                <span className="num font-bold">{formatMoney(data.cash_net ?? 0)}</span>
              </InfoRow>
            </Card>
            <Card title="تولید و فروش">
              <InfoRow label="موترسایکل ساخته‌شده">
                {data.production ? faDigits(data.production.built ?? 0) : "گزارش ثبت نشده"}
              </InfoRow>
              <InfoRow label="قیمت جنس فروخته‌شده">{formatMoney(data.cost_of_goods ?? 0)}</InfoRow>
              <InfoRow label="سود ناخالص">{formatMoney(data.gross_profit ?? 0)}</InfoRow>
            </Card>
          </div>
          <Card title="پرفروش‌ترین قطعات امروز">
            <HBarList
              money
              rows={(data.top_parts ?? []).map((p: any) => ({
                label: p.name_fa,
                value: p.revenue,
                sub: `${faDigits(p.qty)} عدد`,
              }))}
            />
          </Card>
        </>
      ) : null}
    </div>
  );
}

function MonthlyTab() {
  const [preset, setPreset] = useState("365");
  const [range, setRange] = useState(presetRange("365"));
  const { data, loading, error } = useRpc<any>("accounting.monthly", { from: range.from, to: range.to });
  const rows = data?.rows ?? [];

  return (
    <div className="space-y-4">
      <DateRangeFilter
        preset={preset}
        range={range}
        onChange={(p, r) => {
          setPreset(p);
          setRange(r);
        }}
      />
      <ErrorBox message={error} />
      {loading ? (
        <Spinner />
      ) : (
        <>
          <Card title="فروش ماه به ماه">
            <BarChart
              money
              data={rows.map((r: any) => ({
                key: r.month,
                label: r.month,
                value: r.revenue ?? 0,
                detail: `${faDigits(r.sale_count ?? 0)} فروش`,
              }))}
            />
          </Card>
          <DataTable
            rows={rows}
            rowKey={(r: any) => r.month}
            empty="در این بازه معامله‌ای نیست"
            columns={[
              { key: "month", header: "ماه", render: (r: any) => <span className="ltr">{r.month}</span> },
              {
                key: "sale_count",
                header: "فروش‌ها",
                align: "center",
                render: (r: any) => <span className="num">{faDigits(r.sale_count ?? 0)}</span>,
              },
              {
                key: "revenue",
                header: "فروش",
                align: "end",
                render: (r: any) => <span className="num">{formatMoney(r.revenue ?? 0)}</span>,
              },
              {
                key: "collected",
                header: "دریافت شده",
                align: "end",
                render: (r: any) => <span className="num text-emerald-700">{formatMoney(r.collected ?? 0)}</span>,
              },
              {
                key: "expenses",
                header: "مصارف",
                align: "end",
                render: (r: any) => <span className="num text-amber-700">{formatMoney(r.expenses ?? 0)}</span>,
              },
              {
                key: "built",
                header: "موترسایکل ساخته‌شده",
                align: "center",
                render: (r: any) => <span className="num">{faDigits(r.built ?? 0)}</span>,
              },
              {
                key: "margin",
                header: "فروش منهای مصارف",
                align: "end",
                render: (r: any) => <span className="num font-medium">{formatMoney(r.margin ?? 0)}</span>,
              },
            ]}
          />
          <p className="text-xs text-slate-500">
            ستون آخر قیمت تمام‌شده جنس را کم نکرده است. برای سود واقعی یک دوره، برگه «سود و زیان» را ببینید.
          </p>
        </>
      )}
    </div>
  );
}

function ReceivablesTab() {
  const { data, loading, error } = useRpc<any>("accounts.receivables", {});
  return (
    <div className="space-y-4">
      <ErrorBox message={error} />
      <Card>
        <div className="text-sm text-slate-500">مجموع طلب از مشتریان</div>
        <div className="num text-3xl font-bold text-amber-700">{formatMoney(data?.total ?? 0)}</div>
      </Card>
      <DataTable
        loading={loading}
        rows={data?.rows}
        empty="هیچ مشتری بدهکار نیست"
        columns={[
          {
            key: "full_name",
            header: "مشتری",
            render: (r: any) => (
              <Link to={`/customers/${r.id}`} className="font-medium text-brand-700 hover:underline">
                {r.full_name}
                {r.shop_name && <span className="block text-xs font-normal text-slate-400">{r.shop_name}</span>}
              </Link>
            ),
          },
          { key: "phone", header: "تماس", render: (r: any) => <span className="ltr">{r.phone ?? "—"}</span> },
          {
            key: "customer_kind",
            header: "نوع",
            render: (r: any) => CUSTOMER_KINDS[r.customer_kind ?? "retail"] ?? "پرچون",
          },
          {
            key: "last_sale",
            header: "آخرین خرید",
            render: (r: any) => (r.last_sale ? formatDate(r.last_sale) : "—"),
          },
          {
            key: "credit_limit",
            header: "سقف قرضه",
            align: "end",
            render: (r: any) => (r.credit_limit ? formatMoney(r.credit_limit) : "فقط نقد"),
          },
          {
            key: "balance",
            header: "مانده",
            align: "end",
            render: (r: any) => (
              <span
                className={
                  r.credit_limit > 0 && r.balance > r.credit_limit
                    ? "num font-bold text-red-700"
                    : "num font-medium text-amber-700"
                }
              >
                {formatMoney(r.balance)}
              </span>
            ),
          },
        ]}
      />
    </div>
  );
}

function PayablesTab() {
  const { data, loading, error } = useRpc<any>("accounts.payables", {});
  return (
    <div className="space-y-4">
      <ErrorBox message={error} />
      <Card>
        <div className="text-sm text-slate-500">مجموع قرض به تأمین‌کنندگان</div>
        <div className="num text-3xl font-bold text-amber-700">{formatMoney(data?.total ?? 0)}</div>
        <div className="mt-1 text-xs text-slate-500">
          از روی جنسی که رسید شده حساب می‌شود، نه از روی سفارش — سفارش قرض نیست.
        </div>
      </Card>
      <DataTable
        loading={loading}
        rows={data?.rows}
        empty="به هیچ تأمین‌کننده‌ای قرض نیست"
        columns={[
          { key: "name", header: "تأمین‌کننده", render: (r: any) => <span className="font-medium">{r.name}</span> },
          { key: "phone", header: "تماس", render: (r: any) => <span className="ltr">{r.phone ?? "—"}</span> },
          {
            key: "last_purchase",
            header: "آخرین خرید",
            render: (r: any) => (r.last_purchase ? formatDate(r.last_purchase) : "—"),
          },
          {
            key: "balance",
            header: "مانده",
            align: "end",
            render: (r: any) => <span className="num font-medium text-amber-700">{formatMoney(r.balance)}</span>,
          },
        ]}
      />
    </div>
  );
}
