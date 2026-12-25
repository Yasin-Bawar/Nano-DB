import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { ArrowLeftRight, Search, ShieldCheck, ShieldX, SlidersHorizontal, Wrench } from "lucide-react";
import { Badge, Button, Card, Field, Input, PageHeader, Select, StatusBadge, cx } from "../components/ui";
import { DataTable, type Column } from "../components/DataTable";
import { SearchInput } from "../components/inputs";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { useRpc } from "../lib/hooks";
import { rpc } from "../lib/api";
import { FREE_SERVICE_STATE, INVOICE_STATUS, SYNC_STATE } from "../lib/labels";
import { daysUntil, faDigits, formatDate, formatMoney, formatUsd } from "../lib/format";
import { useCardReader } from "../lib/nfc";

export interface Invoice {
  id: string;
  invoice_no: string;
  sale_date: string;
  amount: number;
  amount_usd: number | null;
  exchange_rate: number | null;
  status: string;
  sync_state: string;
  buyer_name: string | null;
  owner_name: string | null;
  owner_phone: string | null;
  is_transferred: boolean;
  transfer_count: number;
  mc_brand: string | null;
  mc_model: string | null;
  mc_chassis_no: string | null;
  bat_brand: string | null;
  bat_serial: string | null;
  bat_warranty_end: string | null;
  bat_warranty_state: string;
  free_service_end: string | null;
  free_service_visits: number;
  free_used: number;
  free_remaining: number;
  free_service_state: string;
}

const EMPTY_FILTERS = {
  q: "",
  chassis_no: "",
  bat_serial: "",
  mc_brand: "",
  status: "",
  warranty_state: "",
  free_service_state: "",
  transferred: "",
};

export default function InvoicesPage() {
  const nav = useNavigate();
  const [f, setF] = useState({ ...EMPTY_FILTERS });
  const [preset, setPreset] = useState("365");
  const [range, setRange] = useState<Range>(presetRange("365"));
  const [more, setMore] = useState(false);

  const set = (k: string, v: string) => setF((s) => ({ ...s, [k]: v }));
  const extraCount = [
    f.chassis_no,
    f.bat_serial,
    f.mc_brand,
    f.warranty_state,
    f.free_service_state,
    f.transferred,
  ].filter(Boolean).length;

  const { data, loading } = useRpc<{ rows: Invoice[]; total: number; amount_sum: number; amount_usd_sum: number }>("invoices.list", {
    ...f,
    from: range.from,
    to: range.to,
    limit: 2000,
  });
  const rows = data?.rows ?? [];

  const columns: Column<Invoice>[] = [
    { key: "invoice_no", header: "شماره", className: "ltr text-left font-medium", sortable: true },
    { key: "sale_date", header: "تاریخ", render: (r) => formatDate(r.sale_date), sortValue: (r) => r.sale_date, sortable: true },
    {
      key: "owner_name",
      header: "مالک فعلی",
      sortable: true,
      render: (r) => (
        <div>
          <div className="flex items-center gap-2 font-medium">
            {r.owner_name ?? "—"}
            {r.is_transferred && (
              <Badge tone="violet">
                <ArrowLeftRight className="me-1 inline size-3" />
                انتقال‌یافته{r.transfer_count > 1 ? ` (${faDigits(r.transfer_count)})` : ""}
              </Badge>
            )}
          </div>
          {r.owner_phone && <div className="text-xs text-slate-500 ltr">{r.owner_phone}</div>}
        </div>
      ),
    },
    {
      key: "buyer_name",
      header: "خریدار اول",
      sortable: true,
      render: (r) => <span className={r.is_transferred ? "text-slate-500" : "text-slate-400"}>{r.buyer_name ?? "—"}</span>,
    },
    {
      key: "mc_brand",
      header: "موترسایکل",
      sortable: true,
      sortValue: (r) => `${r.mc_brand ?? ""} ${r.mc_model ?? ""}`,
      render: (r) => (
        <div>
          <div className="font-medium">
            {r.mc_brand} {r.mc_model}
          </div>
          <div className="text-xs text-slate-500 ltr">{r.mc_chassis_no}</div>
        </div>
      ),
    },
    {
      key: "bat_serial",
      header: "باتری",
      sortable: true,
      render: (r) => (
        <div>
          <div>{r.bat_brand ?? "—"}</div>
          {r.bat_serial && <div className="text-xs text-slate-500 ltr">{r.bat_serial}</div>}
        </div>
      ),
    },
    {
      key: "amount",
      header: "مبلغ",
      align: "end",
      sortable: true,
      render: (r) => (
        <div>
          <div>{formatMoney(r.amount)}</div>
          {!!r.amount_usd && <div className="text-xs text-slate-500">{formatUsd(r.amount_usd)}</div>}
        </div>
      ),
    },
    { key: "warranty", header: "گرانتی باتری", render: (r) => <WarrantyCell row={r} /> },
    { key: "free", header: "آچارکشی", render: (r) => <FreeServiceCell row={r} /> },
    { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={INVOICE_STATUS} value={r.status} /> },
    { key: "sync_state", header: "همگام", render: (r) => <StatusBadge map={SYNC_STATE} value={r.sync_state} /> },
  ];

  return (
    <div className="space-y-5">
      <PageHeader
        title="فاکتورها"
        subtitle={
          data ? (
            <>
              {faDigits(data.total)} فاکتور — مجموع {formatMoney(data.amount_sum)}
              {!!data.amount_usd_sum && <> و {formatUsd(data.amount_usd_sum)}</>}
            </>
          ) : null
        }
        actions={
          <Button variant="primary" onClick={() => nav("/")}>
            فاکتور جدید
          </Button>
        }
      />

      <CounterLookup />

      <Card padded={false}>
        <div className="flex flex-wrap items-end gap-3 border-b border-slate-100 p-4">
          <SearchInput value={f.q} onChange={(v) => set("q", v)} placeholder="مشتری، شاسی، سریال باتری، شماره فاکتور، کارت NFC..." />
          <Select value={f.status} onChange={(e) => set("status", e.target.value)} className="w-40">
            <option value="">همه فاکتورها</option>
            <option value="completed">تکمیل شده</option>
            <option value="voided">باطل شده</option>
          </Select>
          <DateRangeFilter
            preset={preset}
            range={range}
            onChange={(p, r) => {
              setPreset(p);
              setRange(r);
            }}
          />
          <Button icon={<SlidersHorizontal className="size-4" />} onClick={() => setMore((m) => !m)}>
            فیلترهای بیشتر{extraCount > 0 ? ` (${faDigits(extraCount)})` : ""}
          </Button>
          {(extraCount > 0 || f.q) && (
            <Button variant="ghost" onClick={() => setF({ ...EMPTY_FILTERS })}>
              پاک کردن
            </Button>
          )}
        </div>

        {more && (
          <div className="grid gap-4 border-b border-slate-100 bg-slate-50/60 p-4 md:grid-cols-4">
            <Field label="شماره شاسی">
              <Input value={f.chassis_no} className="ltr text-left" onChange={(e) => set("chassis_no", e.target.value)} />
            </Field>
            <Field label="سریال باتری">
              <Input value={f.bat_serial} className="ltr text-left" onChange={(e) => set("bat_serial", e.target.value)} />
            </Field>
            <Field label="برند موترسایکل">
              <Input value={f.mc_brand} onChange={(e) => set("mc_brand", e.target.value)} />
            </Field>
            <Field label="گرانتی باتری">
              <Select value={f.warranty_state} onChange={(e) => set("warranty_state", e.target.value)}>
                <option value="">همه</option>
                <option value="active">گرانتی فعال</option>
                <option value="expired">گرانتی ختم شده</option>
              </Select>
            </Field>
            <Field label="آچارکشی رایگان">
              <Select value={f.free_service_state} onChange={(e) => set("free_service_state", e.target.value)}>
                <option value="">همه</option>
                <option value="available">رایگان باقی‌ست</option>
                <option value="used_up">مراجعه‌ها تمام شده</option>
                <option value="expired">مهلت ختم شده</option>
                <option value="none">ندارد</option>
              </Select>
            </Field>
            <Field label="مالکیت">
              <Select value={f.transferred} onChange={(e) => set("transferred", e.target.value)}>
                <option value="">همه</option>
                <option value="yes">انتقال‌یافته</option>
                <option value="no">دست خریدار اول</option>
              </Select>
            </Field>
          </div>
        )}

        <DataTable
          columns={columns}
          rows={rows}
          loading={loading}
          onRowClick={(r) => nav(`/invoices/${r.id}`)}
          rowClassName={(r) => (r.status === "voided" ? "opacity-60" : "")}
          empty="فاکتوری با این فیلترها پیدا نشد"
        />
      </Card>
    </div>
  );
}

/** The guarantee covers the battery; the motorcycle itself has none. */
export function WarrantyCell({ row }: { row: Invoice }) {
  const state = row.bat_warranty_state;
  if (state === "none") return <span className="text-xs text-slate-400">ندارد</span>;
  const days = row.bat_warranty_end ? daysUntil(row.bat_warranty_end) : 0;
  return (
    <div className="flex items-center gap-1.5 text-xs">
      {state === "active" ? (
        <ShieldCheck className="size-3.5 text-emerald-600" />
      ) : (
        <ShieldX className="size-3.5 text-slate-400" />
      )}
      <span className="text-slate-500">باتری</span>
      <span
        className={cx(
          "font-medium",
          state !== "active" ? "text-slate-400" : days <= 30 ? "text-amber-700" : "text-emerald-700",
        )}
      >
        {formatDate(row.bat_warranty_end)}
      </span>
    </div>
  );
}

/** Visits used out of the allowance, and the date they stop being free. */
export function FreeServiceCell({ row }: { row: Invoice }) {
  const label = FREE_SERVICE_STATE[row.free_service_state];
  if (row.free_service_state === "none") return <span className="text-xs text-slate-400">ندارد</span>;
  return (
    <div className="space-y-0.5 text-xs">
      <div className="flex items-center gap-1.5">
        <Wrench className={cx("size-3.5", row.free_service_state === "available" ? "text-emerald-600" : "text-slate-400")} />
        <span className="font-medium">
          {faDigits(row.free_used)} از {faDigits(row.free_service_visits)}
        </span>
        <Badge tone={label?.tone ?? "slate"}>{label?.label}</Badge>
      </div>
      <div className="text-slate-500">تا {formatDate(row.free_service_end)}</div>
    </div>
  );
}

/**
 * The question asked at the counter: someone walks in with a motorcycle, and
 * the clerk needs to know in one step whether anything is still free.
 */
function CounterLookup() {
  const nav = useNavigate();
  const [q, setQ] = useState("");
  const [result, setResult] = useState<Invoice[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // A card put on the reader opens its factor with nobody touching the
  // keyboard. A reader that types instead lands in the field below and needs
  // the Enter it sends anyway, so both kinds end in the same place.
  useCardReader((uid) => {
    setQ(uid);
    void run(uid);
  });

  const run = async (term?: string) => {
    const needle = (term ?? q).trim();
    if (!needle) return;
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      const out = await rpc<{ rows: Invoice[] }>("invoices.lookup", { q: needle });
      // One factor and one only: open it. A card is scanned to see this
      // machine's warranty and tune-ups, and stopping at a list of one to be
      // clicked is a step that exists only because it was easier to write.
      // Two or more is a real choice, and stays a choice.
      if (out.rows.length === 1) {
        nav(`/invoices/${out.rows[0].id}`);
        return;
      }
      setResult(out.rows);
    } catch (e: any) {
      setError(e?.message ?? "استعلام ناموفق بود");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card
      title={
        <span className="flex items-center gap-2">
          <Search className="size-4.5 text-brand-600" /> استعلام سریع
        </span>
      }
    >
      <div className="flex flex-wrap items-end gap-3">
        <Field
          label="کارت NFC، شماره شاسی، شماره موتور، سریال باتری، شماره فاکتور یا تماس مشتری"
          hint="کارت مشتری را روی ریدر بگذارید — فاکتورش خودش باز می‌شود."
          className="min-w-80 flex-1"
        >
          <Input
            value={q}
            // The cursor sits here when the page opens, so a clerk can scan a
            // card the moment the customer reaches the counter without
            // clicking anything first.
            autoFocus
            className="ltr text-left"
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && run()}
          />
        </Field>
        <Button variant="primary" loading={busy} onClick={() => run()}>
          استعلام
        </Button>
      </div>

      {error && (
        <p role="alert" className="mt-3 text-sm text-red-600">
          {error}
        </p>
      )}
      {result?.length === 0 && <p className="mt-3 text-sm text-slate-500">فاکتوری با این معلومات پیدا نشد.</p>}
      {result && result.length > 0 && (
        <div className="mt-3 grid gap-3 md:grid-cols-2">
          {result.map((r) => {
            const live = r.bat_warranty_state === "active" || r.free_service_state === "available";
            return (
              <button
                key={r.id}
                onClick={() => nav(`/invoices/${r.id}`)}
                className={cx(
                  "rounded-xl p-4 text-start ring-1 transition-colors",
                  live ? "bg-emerald-50 ring-emerald-200 hover:bg-emerald-100" : "bg-slate-50 ring-slate-200 hover:bg-slate-100",
                )}
              >
                <div className="flex items-center justify-between">
                  <span className="font-semibold">{r.owner_name}</span>
                  <span className="text-xs text-slate-500 ltr">{r.invoice_no}</span>
                </div>
                <div className="mt-1 text-sm text-slate-600">
                  {r.mc_brand} {r.mc_model}
                  {r.mc_chassis_no && <span className="ms-2 ltr">{r.mc_chassis_no}</span>}
                </div>
                <div className="mt-2 space-y-1">
                  <WarrantyCell row={r} />
                  <FreeServiceCell row={r} />
                </div>
                {r.status === "voided" && (
                  <div className="mt-2">
                    <Badge tone="red">فاکتور باطل شده</Badge>
                  </div>
                )}
              </button>
            );
          })}
        </div>
      )}
    </Card>
  );
}
