import { useEffect, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Plus, ShieldCheck } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { rpc } from "../lib/api";
import { useDebounced, useHotkey, useRpc } from "../lib/hooks";
import { daysUntil, formatDate, formatMoney, formatNumber } from "../lib/format";
import { SERVICE_STATUS, SYNC_STATE } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { SearchInput, type CustomerOption } from "../components/inputs";
import { Modal } from "../components/Modal";
import { Button, ErrorBox, PageHeader, Select, StatusBadge } from "../components/ui";
import { ServiceForm } from "./ServiceForm";

export default function ServicePage() {
  const nav = useNavigate();
  const { can } = useAuth();
  const [params, setParams] = useSearchParams();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("open");
  const [creating, setCreating] = useState<{ customer: CustomerOption | null; warrantyId: string | null } | null>(null);
  const dq = useDebounced(q);
  const { data, loading, error } = useRpc<any[]>("service.list", { q: dq, status, limit: 2000 });

  // Deep links: /service?new=1, &customer=<id>, &warranty=<id>
  useEffect(() => {
    if (params.get("new") !== "1") return;
    const warrantyId = params.get("warranty");
    const customerId = params.get("customer");
    setParams({}, { replace: true });
    if (warrantyId) {
      rpc<any>("warranties.get", { id: warrantyId }).then((d) => setCreating({ customer: d.customer, warrantyId })).catch(() => setCreating({ customer: null, warrantyId: null }));
    } else if (customerId) {
      rpc<any>("customers.get", { id: customerId }).then((d) => setCreating({ customer: d.customer, warrantyId: null })).catch(() => setCreating({ customer: null, warrantyId: null }));
    } else setCreating({ customer: null, warrantyId: null });
  }, [params, setParams]);
  useHotkey("ctrl+n", () => can("service.edit") && setCreating({ customer: null, warrantyId: null }));

  return (
    <div>
      <PageHeader title="سرویس و ترمیم" subtitle={data ? `${formatNumber(data.length)} سفارش` : undefined}
        actions={can("service.edit") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setCreating({ customer: null, warrantyId: null })}>پذیرش جدید</Button>} />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="شماره، مشتری، سریال، مشکل..." />
        <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-44">
          <option value="open">باز (در جریان)</option>
          <option value="">همه</option>
          {Object.entries(SERVICE_STATUS).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
        </Select>
      </div>
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => nav(`/service/${r.id}`)} columns={[
        { key: "order_no", header: "شماره", render: (r) => <span className="ltr font-medium">{r.order_no}</span> },
        { key: "received_date", header: "دریافت", render: (r) => formatDate(r.received_date) },
        { key: "customer_name", header: "مشتری", render: (r) => <div><div>{r.customer_name}</div><div className="ltr text-right text-xs text-slate-500">{r.customer_phone}</div></div> },
        { key: "item", header: "جنس", sortable: false, render: (r) => <span className="ltr text-xs">{r.bicycle_serial ?? r.battery_serial ?? r.item_description ?? "—"}</span> },
        { key: "problem", header: "مشکل", render: (r) => <span className="line-clamp-1 max-w-64">{r.is_warranty_claim && <ShieldCheck className="me-1 inline size-4 text-brand-600" />}{r.problem}</span> },
        { key: "technician_name", header: "تخنیکار" },
        { key: "promised_date", header: "وعده", render: (r) => {
          const late = r.promised_date && !["delivered", "cancelled", "ready"].includes(r.status) && daysUntil(r.promised_date) < 0;
          return <span className={late ? "font-semibold text-red-600" : ""}>{formatDate(r.promised_date)}</span>;
        } },
        { key: "total", header: "هزینه", align: "end", render: (r) => formatMoney(r.total) },
        { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={SERVICE_STATUS} value={r.status} /> },
        { key: "sync_state", header: "همگام", render: (r) => <StatusBadge map={SYNC_STATE} value={r.sync_state} /> },
      ]} />
      <Modal open={!!creating} onClose={() => setCreating(null)} size="lg" title="پذیرش سرویس / ترمیم">
        {creating && <ServiceForm order={null} customer={creating.customer} warrantyId={creating.warrantyId} onCancel={() => setCreating(null)}
          onSaved={(r) => { setCreating(null); nav(`/service/${r.id}?print=1`); }} />}
      </Modal>
    </div>
  );
}
