import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { Plus } from "lucide-react";
import { useRpc, useDebounced } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { formatDate, formatMoney, formatNumber, faDigits } from "../lib/format";
import { BATTERY_STATUS, CHEMISTRY } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateInput, MoneyInput, NumberInput, SearchInput } from "../components/inputs";
import { Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Button, ErrorBox, Field, Input, PageHeader, Select, StatusBadge, Textarea } from "../components/ui";

const MANUAL = ["in_stock", "in_service", "returned", "written_off"];

function BatteryForm({ open, id, onClose, onSaved }: { open: boolean; id: string | null; onClose: () => void; onSaved: () => void }) {
  const { can } = useAuth();
  const toast = useToast();
  const [f, setF] = useState<any>({});
  const [detail, setDetail] = useState<any>(null);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    setErr(null);
    setDetail(null);
    if (id) rpc<any>("batteries.get", { id }).then((d) => { setDetail(d); setF(d.battery); });
    else setF({ status: "in_stock", chemistry: "lithium_ion", warranty_months: 6, voltage: 48, received_date: new Date().toISOString().slice(0, 10) });
  }, [open, id]);
  const set = (k: string, v: any) => setF((s: any) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const locked = f.status === "sold" || f.status === "installed";
  const editable = can("inventory.edit");
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const keys = ["brand", "model", "serial", "chemistry", "voltage", "capacity_ah", "supplier", "received_date", "purchase_price", "sale_price", "warranty_months", "status", "notes"];
      const row: any = Object.fromEntries(keys.filter((k) => k in f).map((k) => [k, f[k] === "" ? null : f[k]]));
      if (id) row.id = id;
      await rpc("batteries.save", { row });
      toast.success("بتری ذخیره شد");
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open={open} onClose={onClose} size="lg" title={id ? `بتری ${f.serial ?? ""}` : "ثبت بتری جدید"}
      footer={editable ? <><Button variant="primary" loading={busy} onClick={save}>ذخیره</Button><Button onClick={onClose}>انصراف</Button></> : <Button onClick={onClose}>بستن</Button>}>
      <div className="grid gap-4 md:grid-cols-3">
        {err && !err.field && <div className="md:col-span-3"><ErrorBox message={err.message} /></div>}
        <Field label="شماره سریال" required error={fe("serial")}><Input value={f.serial ?? ""} onChange={(e) => set("serial", e.target.value)} className="ltr text-left uppercase" disabled={!editable || f.status === "sold"} /></Field>
        <Field label="برند" required error={fe("brand")}><Input value={f.brand ?? ""} onChange={(e) => set("brand", e.target.value)} disabled={!editable} /></Field>
        <Field label="مدل" error={fe("model")}><Input value={f.model ?? ""} onChange={(e) => set("model", e.target.value)} disabled={!editable} /></Field>
        <Field label="نوع بتری" required error={fe("chemistry")}>
          <Select value={f.chemistry ?? "lithium_ion"} onChange={(e) => set("chemistry", e.target.value)} disabled={!editable}>
            {Object.entries(CHEMISTRY).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        </Field>
        <Field label="ولتاژ (V)" error={fe("voltage")}><NumberInput value={f.voltage} onChange={(v) => set("voltage", v)} /></Field>
        <Field label="ظرفیت (Ah)" error={fe("capacity_ah")}><NumberInput value={f.capacity_ah} onChange={(v) => set("capacity_ah", v)} /></Field>
        <Field label="تامین‌کننده"><Input value={f.supplier ?? ""} onChange={(e) => set("supplier", e.target.value)} disabled={!editable} /></Field>
        <Field label="تاریخ دریافت"><DateInput value={f.received_date} onChange={(v) => set("received_date", v)} allowEmpty disabled={!editable} /></Field>
        <Field label="گرانتی (ماه)" error={fe("warranty_months")}><NumberInput value={f.warranty_months} onChange={(v) => set("warranty_months", v)} /></Field>
        {can("inventory.view_cost") && <Field label="قیمت خرید" error={fe("purchase_price")}><MoneyInput value={f.purchase_price} onChange={(v) => set("purchase_price", v)} disabled={!editable} /></Field>}
        <Field label="قیمت فروش" required error={fe("sale_price")}><MoneyInput value={f.sale_price} onChange={(v) => set("sale_price", v)} disabled={!editable} /></Field>
        <Field label="وضعیت" error={fe("status")}>
          <Select value={f.status ?? "in_stock"} onChange={(e) => set("status", e.target.value)} disabled={!editable || locked}>
            {(locked ? [f.status] : MANUAL).map((s: string) => <option key={s} value={s}>{BATTERY_STATUS[s].label}</option>)}
          </Select>
        </Field>
        <Field label="یادداشت" className="md:col-span-3"><Textarea value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} disabled={!editable} /></Field>
      </div>
      {detail && (detail.warranties.length > 0 || detail.services.length > 0) && (
        <div className="mt-5 space-y-2 rounded-xl bg-slate-50 p-4 text-sm">
          <div className="font-semibold text-slate-700">سوابق</div>
          {detail.warranties.map((w: any) => <div key={w.id}>گرانتی <Link className="text-brand-700 underline ltr" to={`/warranties/${w.id}`}>{w.warranty_no}</Link> تا {formatDate(w.end_date)}</div>)}
          {detail.services.map((s: any) => <div key={s.id}>ترمیم <Link className="text-brand-700 underline ltr" to={`/service/${s.id}`}>{s.order_no}</Link> — {s.problem}</div>)}
        </div>
      )}
    </Modal>
  );
}

export default function BatteriesPage() {
  const { can } = useAuth();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("in_stock");
  const [params, setParams] = useSearchParams();
  const [edit, setEdit] = useState<{ id: string | null } | null>(params.get("open") ? { id: params.get("open") } : null);
  useEffect(() => { if (params.get("open")) setParams({}, { replace: true }); }, [params, setParams]);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<any[]>("batteries.list", { q: dq, status, limit: 1000 });
  return (
    <div>
      <PageHeader
        title="بتری‌ها"
        subtitle={data ? `${formatNumber(data.length)} مورد` : undefined}
        actions={<>
          <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-44">
            <option value="">همه وضعیت‌ها</option>
            {Object.entries(BATTERY_STATUS).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
          </Select>
          <SearchInput value={q} onChange={setQ} placeholder="سریال، برند یا مدل..." />
          {can("inventory.edit") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEdit({ id: null })}>بتری جدید</Button>}
        </>}
      />
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => setEdit({ id: r.id })} columns={[
        { key: "serial", header: "سریال", render: (r) => <span className="font-medium ltr">{r.serial}</span> },
        { key: "brand", header: "برند / مدل", render: (r) => `${r.brand} ${r.model ?? ""}` },
        { key: "chemistry", header: "نوع", render: (r) => CHEMISTRY[r.chemistry] ?? r.chemistry },
        { key: "spec", header: "مشخصات", sortable: false, render: (r) => <span className="ltr">{faDigits(`${r.voltage ?? "-"}V ${r.capacity_ah ?? "-"}Ah`)}</span> },
        { key: "bicycle_serial", header: "روی بایسکل", render: (r) => <span className="ltr text-xs">{r.bicycle_serial ?? "—"}</span> },
        { key: "sale_price", header: "قیمت فروش", align: "end", render: (r) => formatMoney(r.sale_price) },
        { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={BATTERY_STATUS} value={r.status} /> },
      ]} />
      <BatteryForm open={!!edit} id={edit?.id ?? null} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); }} />
    </div>
  );
}
