import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { Plus } from "lucide-react";
import { useRpc, useDebounced } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { formatDate, formatMoney, formatNumber } from "../lib/format";
import { BICYCLE_STATUS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateInput, MoneyInput, NumberInput, SearchInput } from "../components/inputs";
import { Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Button, ErrorBox, Field, Input, PageHeader, Select, StatusBadge, Textarea } from "../components/ui";

const MANUAL = ["in_stock", "reserved", "in_service", "returned", "written_off"];

function BicycleForm({ open, id, onClose, onSaved }: { open: boolean; id: string | null; onClose: () => void; onSaved: () => void }) {
  const { can } = useAuth();
  const toast = useToast();
  const [f, setF] = useState<any>({});
  const [detail, setDetail] = useState<any>(null);
  const [batteries, setBatteries] = useState<any[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    setErr(null);
    setDetail(null);
    if (id) {
      rpc<any>("bicycles.get", { id }).then((d) => { setDetail(d); setF(d.bicycle); });
    } else {
      setF({ status: "in_stock", warranty_months: 12, received_date: new Date().toISOString().slice(0, 10) });
    }
    rpc<any[]>("batteries.list", { status: "in_stock", limit: 500 }).then(setBatteries).catch(() => setBatteries([]));
  }, [open, id]);
  const set = (k: string, v: any) => setF((s: any) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const sold = f.status === "sold";
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const keys = ["brand", "model", "color", "frame_serial", "motor_serial", "model_year", "motor_power_w", "supplier", "received_date", "purchase_price", "sale_price", "warranty_months", "status", "battery_id", "notes"];
      const row: any = Object.fromEntries(keys.filter((k) => k in f).map((k) => [k, f[k] === "" ? null : f[k]]));
      if (id) row.id = id;
      await rpc("bicycles.save", { row });
      toast.success("بایسکل ذخیره شد");
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  const editable = can("inventory.edit");
  const battOptions = [...batteries, ...(detail?.battery ? [detail.battery] : [])];
  return (
    <Modal open={open} onClose={onClose} size="lg" title={id ? `بایسکل ${f.frame_serial ?? ""}` : "ثبت بایسکل برقی جدید"}
      footer={editable ? <><Button variant="primary" loading={busy} onClick={save}>ذخیره</Button><Button onClick={onClose}>انصراف</Button></> : <Button onClick={onClose}>بستن</Button>}>
      <div className="grid gap-4 md:grid-cols-3">
        {err && !err.field && <div className="md:col-span-3"><ErrorBox message={err.message} /></div>}
        <Field label="برند" required error={fe("brand")}><Input value={f.brand ?? ""} onChange={(e) => set("brand", e.target.value)} disabled={!editable} /></Field>
        <Field label="مدل" required error={fe("model")}><Input value={f.model ?? ""} onChange={(e) => set("model", e.target.value)} disabled={!editable} /></Field>
        <Field label="رنگ" error={fe("color")}><Input value={f.color ?? ""} onChange={(e) => set("color", e.target.value)} disabled={!editable} /></Field>
        <Field label="شماره شاسی (فریم)" required error={fe("frame_serial")}><Input value={f.frame_serial ?? ""} onChange={(e) => set("frame_serial", e.target.value)} className="ltr text-left uppercase" disabled={!editable || sold} /></Field>
        <Field label="شماره موتور" error={fe("motor_serial")}><Input value={f.motor_serial ?? ""} onChange={(e) => set("motor_serial", e.target.value)} className="ltr text-left" disabled={!editable} /></Field>
        <Field label="قدرت موتور (وات)" error={fe("motor_power_w")}><NumberInput value={f.motor_power_w} onChange={(v) => set("motor_power_w", v)} /></Field>
        <Field label="سال تولید" error={fe("model_year")}><NumberInput value={f.model_year} onChange={(v) => set("model_year", v)} /></Field>
        <Field label="تامین‌کننده" error={fe("supplier")}><Input value={f.supplier ?? ""} onChange={(e) => set("supplier", e.target.value)} disabled={!editable} /></Field>
        <Field label="تاریخ دریافت" error={fe("received_date")}><DateInput value={f.received_date} onChange={(v) => set("received_date", v)} allowEmpty disabled={!editable} /></Field>
        {can("inventory.view_cost") && <Field label="قیمت خرید" error={fe("purchase_price")}><MoneyInput value={f.purchase_price} onChange={(v) => set("purchase_price", v)} disabled={!editable} /></Field>}
        <Field label="قیمت فروش" required error={fe("sale_price")}><MoneyInput value={f.sale_price} onChange={(v) => set("sale_price", v)} disabled={!editable} /></Field>
        <Field label="گرانتی (ماه)" error={fe("warranty_months")}><NumberInput value={f.warranty_months} onChange={(v) => set("warranty_months", v)} /></Field>
        <Field label="وضعیت" error={fe("status")}>
          <Select value={f.status ?? "in_stock"} onChange={(e) => set("status", e.target.value)} disabled={!editable || sold}>
            {(sold ? ["sold"] : MANUAL).map((s) => <option key={s} value={s}>{BICYCLE_STATUS[s].label}</option>)}
          </Select>
        </Field>
        <Field label="بتری نصب شده" error={fe("battery_id")} className="md:col-span-2" hint="بتری انتخاب شده هنگام فروش همراه بایسکل فروخته می‌شود و گرانتی جداگانه می‌گیرد">
          <Select value={f.battery_id ?? ""} onChange={(e) => set("battery_id", e.target.value || null)} disabled={!editable || sold}>
            <option value="">بدون بتری</option>
            {battOptions.map((b) => <option key={b.id} value={b.id}>{b.serial} — {b.brand} {b.voltage ?? ""}V {b.capacity_ah ?? ""}Ah</option>)}
          </Select>
        </Field>
        <Field label="یادداشت" className="md:col-span-3"><Textarea value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} disabled={!editable} /></Field>
      </div>
      {detail && (detail.sale || detail.warranties.length > 0 || detail.services.length > 0) && (
        <div className="mt-5 space-y-2 rounded-xl bg-slate-50 p-4 text-sm">
          <div className="font-semibold text-slate-700">سوابق</div>
          {detail.sale && <div>فروخته شده به <Link className="text-brand-700 underline" to={`/customers/${detail.sale.customer_id}`}>{detail.sale.customer_name}</Link> با فاکتور <Link className="text-brand-700 underline ltr" to={`/sales/${detail.sale.id}`}>{detail.sale.invoice_no}</Link> در {formatDate(detail.sale.sale_date)}</div>}
          {detail.warranties.map((w: any) => <div key={w.id}>گرانتی <Link className="text-brand-700 underline ltr" to={`/warranties/${w.id}`}>{w.warranty_no}</Link> تا {formatDate(w.end_date)}</div>)}
          {detail.services.map((s: any) => <div key={s.id}>ترمیم <Link className="text-brand-700 underline ltr" to={`/service/${s.id}`}>{s.order_no}</Link> — {s.problem}</div>)}
        </div>
      )}
    </Modal>
  );
}

export default function BicyclesPage() {
  const { can } = useAuth();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("in_stock");
  const [params, setParams] = useSearchParams();
  const [edit, setEdit] = useState<{ id: string | null } | null>(params.get("open") ? { id: params.get("open") } : null);
  useEffect(() => { if (params.get("open")) setParams({}, { replace: true }); }, [params, setParams]);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<any[]>("bicycles.list", { q: dq, status, limit: 1000 });
  return (
    <div>
      <PageHeader
        title="بایسکل‌های برقی"
        subtitle={data ? `${formatNumber(data.length)} مورد` : undefined}
        actions={<>
          <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-40">
            <option value="">همه وضعیت‌ها</option>
            {Object.entries(BICYCLE_STATUS).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
          </Select>
          <SearchInput value={q} onChange={setQ} placeholder="برند، مدل، شماره شاسی یا موتور..." />
          {can("inventory.edit") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEdit({ id: null })}>بایسکل جدید</Button>}
        </>}
      />
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => setEdit({ id: r.id })} columns={[
        { key: "frame_serial", header: "شماره شاسی", render: (r) => <span className="font-medium ltr">{r.frame_serial}</span> },
        { key: "brand", header: "برند / مدل", render: (r) => `${r.brand} ${r.model}` },
        { key: "color", header: "رنگ" },
        { key: "battery_serial", header: "بتری", render: (r) => <span className="ltr text-xs">{r.battery_serial ?? "—"}</span> },
        { key: "received_date", header: "تاریخ دریافت", render: (r) => formatDate(r.received_date) },
        ...(can("inventory.view_cost") ? [{ key: "purchase_price", header: "قیمت خرید", align: "end" as const, render: (r: any) => formatMoney(r.purchase_price) }] : []),
        { key: "sale_price", header: "قیمت فروش", align: "end", render: (r) => <span className="font-semibold">{formatMoney(r.sale_price)}</span> },
        { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={BICYCLE_STATUS} value={r.status} /> },
      ]} />
      <BicycleForm open={!!edit} id={edit?.id ?? null} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); }} />
    </div>
  );
}
