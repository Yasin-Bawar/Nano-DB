import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { ScanSearch, ShieldCheck, ShieldX } from "lucide-react";
import { rpc } from "../lib/api";
import { useDebounced, useRpc } from "../lib/hooks";
import { daysUntil, formatDate, formatNumber } from "../lib/format";
import { ITEM_TYPES, WARRANTY_STATUS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { SearchInput } from "../components/inputs";
import { Button, Card, ErrorBox, Input, PageHeader, Select, StatusBadge } from "../components/ui";

/** Quick check at the counter: scan or type a serial number. */
function WarrantyLookup() {
  const nav = useNavigate();
  const [q, setQ] = useState("");
  const [rows, setRows] = useState<any[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    setErr(null);
    try {
      setRows(await rpc<any[]>("warranties.lookup", { q }));
    } catch (e: any) {
      setErr(e.message);
      setRows(null);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card title={<span className="flex items-center gap-2"><ScanSearch className="size-5 text-brand-600" />استعلام سریع گرانتی</span>} className="mb-4">
      <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); run(); }}>
        <Input value={q} onChange={(e) => setQ(e.target.value)} placeholder="سریال شاسی / سریال بتری / شماره گرانتی / شماره تماس" className="ltr max-w-xl text-left" />
        <Button type="submit" variant="primary" loading={busy}>استعلام</Button>
      </form>
      <ErrorBox message={err} />
      {rows && rows.length === 0 && <p className="mt-3 text-sm text-slate-500">گرانتی با این مشخصات پیدا نشد.</p>}
      {rows && rows.map((w) => {
        const ok = w.status === "active";
        return (
          <button key={w.id} onClick={() => nav(`/warranties/${w.id}`)}
            className={`mt-3 flex w-full items-center gap-4 rounded-xl border p-4 text-start ${ok ? "border-emerald-200 bg-emerald-50" : "border-red-200 bg-red-50"}`}>
            {ok ? <ShieldCheck className="size-10 text-emerald-600" /> : <ShieldX className="size-10 text-red-500" />}
            <div className="flex-1">
              <div className="text-lg font-bold">{ok ? "گرانتی معتبر است" : WARRANTY_STATUS[w.status]?.label}</div>
              <div className="latin-digits text-sm">{w.description} — <span className="ltr">{w.serial}</span></div>
              <div className="text-sm text-slate-600">{w.customer_name} — <span className="ltr">{w.customer_phone}</span></div>
            </div>
            <div className="text-end text-sm">
              <div>ختم: <b>{formatDate(w.end_date)}</b></div>
              {ok && <div className="text-emerald-700">{formatNumber(daysUntil(w.end_date))} روز باقی‌مانده</div>}
            </div>
          </button>
        );
      })}
    </Card>
  );
}

export default function WarrantiesPage() {
  const nav = useNavigate();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("active");
  const [expiring, setExpiring] = useState("");
  const dq = useDebounced(q);
  const { data, loading, error } = useRpc<any[]>("warranties.list", { q: dq, status, expiring_days: expiring ? Number(expiring) : null, limit: 2000 });
  return (
    <div>
      <PageHeader title="گرانتی‌ها" subtitle={data ? `${formatNumber(data.length)} گرانتی` : undefined} />
      <WarrantyLookup />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="شماره، سریال، مشتری..." />
        <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-36">
          <option value="">همه</option>
          <option value="active">فعال</option>
          <option value="expired">ختم شده</option>
          <option value="void">باطل</option>
        </Select>
        <Select value={expiring} onChange={(e) => setExpiring(e.target.value)} className="w-48">
          <option value="">همه تاریخ‌ها</option>
          <option value="30">ختم در ۳۰ روز آینده</option>
          <option value="90">ختم در ۹۰ روز آینده</option>
        </Select>
      </div>
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => nav(`/warranties/${r.id}`)} columns={[
        { key: "warranty_no", header: "شماره", render: (r) => <span className="ltr font-medium">{r.warranty_no}</span> },
        { key: "item_type", header: "نوع", render: (r) => ITEM_TYPES[r.item_type] },
        { key: "serial", header: "سریال", render: (r) => <span className="ltr text-xs">{r.serial}</span> },
        { key: "customer_name", header: "مشتری", render: (r) => <div><div>{r.customer_name}</div><div className="ltr text-right text-xs text-slate-500">{r.customer_phone}</div></div> },
        { key: "invoice_no", header: "فاکتور", render: (r) => <span className="ltr text-xs">{r.invoice_no ?? ""}</span> },
        { key: "start_date", header: "شروع", render: (r) => formatDate(r.start_date) },
        { key: "end_date", header: "ختم", render: (r) => {
          const d = daysUntil(r.end_date);
          return <span className={r.status === "active" && d <= 30 ? "font-semibold text-amber-700" : ""}>{formatDate(r.end_date)}</span>;
        } },
        { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={WARRANTY_STATUS} value={r.status} /> },
      ]} />
    </div>
  );
}
