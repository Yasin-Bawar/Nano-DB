import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Plus } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { rpc } from "../lib/api";
import { useDebounced, useRpc } from "../lib/hooks";
import { formatDate, formatMoney, formatNumber } from "../lib/format";
import { PAYMENT_METHODS, PAYMENT_STATUS, SYNC_STATE } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { SearchInput } from "../components/inputs";
import { ConfirmDialog } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Button, ErrorBox, PageHeader, Select, StatusBadge } from "../components/ui";
import { PaymentForm } from "./PaymentForm";

export default function PaymentsPage() {
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("valid");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const [open, setOpen] = useState(false);
  const [voiding, setVoiding] = useState<any | null>(null);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<any[]>("payments.list", { q: dq, status, from: range.from, to: range.to, limit: 2000 });
  const sum = (data ?? []).filter((p) => p.status === "valid").reduce((a, p) => a + p.amount, 0);
  const byMethod = Object.entries(
    (data ?? []).filter((p) => p.status === "valid").reduce<Record<string, number>>((a, p) => ({ ...a, [p.method]: (a[p.method] ?? 0) + p.amount }), {}),
  );
  return (
    <div>
      <PageHeader
        title="پرداخت‌ها و دریافت‌ها"
        subtitle={data ? <>{formatNumber(data.length)} رسید — مجموع دریافت {formatMoney(sum)}{byMethod.length > 1 && <> ({byMethod.map(([m, v]) => `${PAYMENT_METHODS[m] ?? m}: ${formatMoney(v)}`).join("، ")})</>}</> : undefined}
        actions={can("payments.create") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setOpen(true)}>دریافت پول</Button>}
      />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="رسید، مشتری، فاکتور، مرجع..." />
        <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-36">
          <option value="">همه</option>
          <option value="valid">معتبر</option>
          <option value="voided">باطل شده</option>
        </Select>
        <DateRangeFilter preset={preset} range={range} onChange={(p, r) => { setPreset(p); setRange(r); }} />
      </div>
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data}
        onRowClick={(r) => (r.sale_id ? nav(`/sales/${r.sale_id}`) : nav(`/customers/${r.customer_id}`))}
        rowClassName={(r) => (r.status === "voided" ? "opacity-60" : undefined)}
        columns={[
          { key: "receipt_no", header: "رسید", render: (r) => <span className="ltr font-medium">{r.receipt_no}</span> },
          { key: "payment_date", header: "تاریخ", render: (r) => formatDate(r.payment_date) },
          { key: "customer_name", header: "مشتری" },
          { key: "invoice_no", header: "فاکتور", render: (r) => <span className="ltr text-xs">{r.invoice_no ?? "حساب عمومی"}</span> },
          { key: "method", header: "روش", render: (r) => PAYMENT_METHODS[r.method] ?? r.method },
          { key: "reference", header: "مرجع", render: (r) => <span className="ltr text-xs">{r.reference ?? ""}</span> },
          { key: "received_by_name", header: "دریافت کننده" },
          { key: "amount", header: "مبلغ", align: "end", render: (r) => <b>{formatMoney(r.amount)}</b> },
          { key: "status", header: "وضعیت", render: (r) => <span title={r.void_reason ?? ""}><StatusBadge map={PAYMENT_STATUS} value={r.status} /></span> },
          { key: "sync_state", header: "همگام", render: (r) => <StatusBadge map={SYNC_STATE} value={r.sync_state} /> },
          ...(can("payments.void") ? [{ key: "x", header: "", sortable: false, render: (r: any) => r.status === "valid" && (
            <Button size="sm" variant="ghost" onClick={(e) => { e.stopPropagation(); setVoiding(r); }}>ابطال</Button>
          ) }] : []),
        ]} />
      <PaymentForm open={open} onClose={() => setOpen(false)} onSaved={() => { setOpen(false); reload(); }} />
      <ConfirmDialog open={!!voiding} danger requireReason title="ابطال پرداخت" confirmLabel="ابطال پرداخت"
        message={<>رسید <b className="ltr">{voiding?.receipt_no}</b> از {voiding?.customer_name} به مبلغ {formatMoney(voiding?.amount)} باطل شود؟</>}
        onClose={() => setVoiding(null)}
        onConfirm={async (reason) => {
          try {
            await rpc("payments.void", { id: voiding.id, reason });
            toast.success("پرداخت باطل شد");
            setVoiding(null);
            reload();
          } catch (e: any) { toast.error(e.message); }
        }} />
    </div>
  );
}
