import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Plus } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { useDebounced, useRpc } from "../lib/hooks";
import { formatDate, formatMoney, formatNumber } from "../lib/format";
import { SALE_STATUS, SYNC_STATE } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { SearchInput } from "../components/inputs";
import { Button, ErrorBox, Kbd, PageHeader, Select, StatusBadge } from "../components/ui";

export default function SalesPage() {
  const nav = useNavigate();
  const { can } = useAuth();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const dq = useDebounced(q);
  const { data, loading, error } = useRpc<any[]>("sales.list", { q: dq, status, from: range.from, to: range.to, limit: 2000 });
  const valid = (data ?? []).filter((s) => s.status === "completed");
  const total = valid.reduce((a, s) => a + s.total, 0);
  const due = valid.reduce((a, s) => a + Math.max(0, s.balance), 0);
  return (
    <div>
      <PageHeader
        title="فروشات"
        subtitle={data ? <>{formatNumber(valid.length)} فاکتور — مجموع {formatMoney(total)} — باقی‌داری {formatMoney(due)}</> : undefined}
        actions={can("sales.create") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => nav("/sales/new")}>فاکتور جدید <Kbd>F2</Kbd></Button>}
      />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="شماره فاکتور، مشتری، سریال..." />
        <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-40">
          <option value="">همه فاکتورها</option>
          <option value="completed">تکمیل شده</option>
          <option value="unpaid">دارای باقی‌داری</option>
          <option value="voided">باطل شده</option>
        </Select>
        <DateRangeFilter preset={preset} range={range} onChange={(p, r) => { setPreset(p); setRange(r); }} />
      </div>
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => nav(`/sales/${r.id}`)}
        rowClassName={(r) => (r.status === "voided" ? "opacity-60" : undefined)}
        columns={[
          { key: "invoice_no", header: "شماره", render: (r) => <span className="ltr font-medium">{r.invoice_no}</span> },
          { key: "sale_date", header: "تاریخ", render: (r) => formatDate(r.sale_date) },
          { key: "customer_name", header: "مشتری", render: (r) => <div><div className="font-medium">{r.customer_name}</div><div className="ltr text-right text-xs text-slate-500">{r.customer_phone}</div></div> },
          { key: "seller_name", header: "فروشنده" },
          { key: "total", header: "مجموع", align: "end", render: (r) => formatMoney(r.total) },
          { key: "paid", header: "پرداخت شده", align: "end", render: (r) => formatMoney(r.paid) },
          { key: "balance", header: "باقی‌مانده", align: "end", render: (r) => r.status === "completed" && r.balance > 0 ? <span className="font-semibold text-red-600">{formatMoney(r.balance)}</span> : "—" },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={SALE_STATUS} value={r.status} /> },
          { key: "sync_state", header: "همگام", render: (r) => <StatusBadge map={SYNC_STATE} value={r.sync_state} /> },
        ]} />
    </div>
  );
}
