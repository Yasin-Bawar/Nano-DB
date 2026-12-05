import { useEffect, useState } from "react";
import { ShieldCheck } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { formatDate, formatMoney, todayIso } from "../lib/format";
import { ITEM_TYPES, SERVICE_STATUS, WARRANTY_STATUS } from "../lib/labels";
import { CustomerPicker, DateInput, MoneyInput, type CustomerOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Badge, Button, ErrorBox, Field, Input, Select, Textarea } from "../components/ui";

export interface ServiceFormProps {
  /** Existing order (edit) or null (new). */
  order: any | null;
  customer?: CustomerOption | null;
  /** Pre-select this warranty (warranty claim from the warranty page). */
  warrantyId?: string | null;
  onSaved: (row: any) => void;
  onCancel?: () => void;
}

export function ServiceForm({ order, customer: initialCustomer, warrantyId, onSaved, onCancel }: ServiceFormProps) {
  const { can } = useAuth();
  const toast = useToast();
  const editable = can("service.edit");
  const [customer, setCustomer] = useState<CustomerOption | null>(initialCustomer ?? null);
  const [items, setItems] = useState<any[]>([]);
  const [techs, setTechs] = useState<any[]>([]);
  const [f, setF] = useState<any>(() => order ?? { received_date: todayIso(), status: "received", labor_cost: 0, parts_cost: 0, is_warranty_claim: false });
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const set = (k: string, v: any) => setF((s: any) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);

  useEffect(() => { rpc<any[]>("service.technicians").then(setTechs).catch(() => {}); }, []);
  useEffect(() => { setCustomer(initialCustomer ?? null); }, [initialCustomer]);
  useEffect(() => {
    if (!customer) return setItems([]);
    rpc<any[]>("service.customer_items", { customer_id: customer.id }).then((rows) => {
      setItems(rows);
      if (warrantyId && !order) {
        const it = rows.find((r) => r.warranty_id === warrantyId);
        if (it) pickItem(it, true);
      }
    }).catch(() => setItems([]));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [customer, warrantyId]);

  const itemKey = f.bicycle_id ? `bicycle:${f.bicycle_id}` : f.battery_id ? `battery:${f.battery_id}` : "";
  const selected = items.find((i) => `${i.item_type}:${i.item_id}` === itemKey);
  const warrantyActive = selected?.warranty_status === "active";

  function pickItem(it: any | undefined, claim = false) {
    setF((s: any) => ({
      ...s,
      bicycle_id: it?.item_type === "bicycle" ? it.item_id : null,
      battery_id: it?.item_type === "battery" ? it.item_id : null,
      warranty_id: it?.warranty_id ?? null,
      is_warranty_claim: claim && it?.warranty_status === "active",
      item_description: it ? null : s.item_description,
    }));
  }

  const save = async () => {
    if (!customer) { setErr(new ApiError("VALIDATION", "مشتری را انتخاب کنید", "customer_id")); return; }
    setBusy(true);
    setErr(null);
    try {
      const keys = ["bicycle_id", "battery_id", "warranty_id", "item_description", "is_warranty_claim", "received_date", "promised_date", "problem", "diagnosis", "work_done", "status", "technician_id", "labor_cost", "parts_cost", "delivered_date", "notes"];
      const row: any = Object.fromEntries(keys.map((k) => [k, f[k] === "" || f[k] === undefined ? null : f[k]]));
      row.customer_id = customer.id;
      if (!row.is_warranty_claim) row.is_warranty_claim = false;
      if (order) row.id = order.id;
      const r = await rpc("service.save", { row });
      toast.success(order ? "سفارش سرویس ذخیره شد" : "سفارش سرویس ثبت شد");
      onSaved(r);
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const total = (f.labor_cost ?? 0) + (f.parts_cost ?? 0);
  const locked = order && ["delivered", "cancelled"].includes(order.status) && !can("settings.manage");
  const disabled = !editable || !!locked;

  return (
    <div className="space-y-4">
      {err && !err.field && <ErrorBox message={err.message} />}
      {locked && <div className="rounded-lg bg-slate-100 p-2 text-sm text-slate-600">این سفارش بسته شده و فقط مدیر می‌تواند آن را ویرایش کند.</div>}
      <div className="grid gap-4 md:grid-cols-2">
        <Field label="مشتری" required error={fe("customer_id")}>
          {order ? <div className="flex h-10 items-center gap-3 rounded-lg bg-slate-50 px-3 text-sm">{customer?.full_name} <span className="ltr text-slate-500">{customer?.phone}</span></div>
            : <CustomerPicker value={customer} onChange={(c) => { setCustomer(c); pickItem(undefined); }} autoFocus={!initialCustomer} />}
        </Field>
        <Field label="جنس" hint={customer && items.length === 0 ? "این مشتری از این فروشگاه بایسکل یا بتری نخریده است" : undefined}>
          <Select value={itemKey} disabled={disabled || !customer} onChange={(e) => pickItem(items.find((i) => `${i.item_type}:${i.item_id}` === e.target.value))}>
            <option value="">جنس دیگر (خارج از فروشگاه)</option>
            {items.map((i) => (
              <option key={`${i.item_type}:${i.item_id}`} value={`${i.item_type}:${i.item_id}`}>
                {ITEM_TYPES[i.item_type]} — {i.serial} {i.warranty_status === "active" ? "(گرانتی فعال)" : ""}
              </option>
            ))}
          </Select>
        </Field>
        {!itemKey && (
          <Field label="شرح جنس" className="md:col-span-2"><Input value={f.item_description ?? ""} onChange={(e) => set("item_description", e.target.value)} placeholder="مثلاً: بایسکل برقی برند ... رنگ ..." disabled={disabled} /></Field>
        )}
        {selected && (
          <div className="md:col-span-2 flex flex-wrap items-center gap-3 rounded-lg border border-slate-200 bg-slate-50 p-3 text-sm">
            <span>{selected.description}</span>
            {selected.warranty_no ? <>
              <span className="ltr text-xs">{selected.warranty_no}</span>
              <Badge tone={WARRANTY_STATUS[selected.warranty_status]?.tone}>{WARRANTY_STATUS[selected.warranty_status]?.label}</Badge>
              <span className="text-slate-500">ختم: {formatDate(selected.end_date)}</span>
            </> : <span className="text-slate-500">بدون گرانتی</span>}
          </div>
        )}
        <label className={`md:col-span-2 flex items-center gap-2 text-sm ${warrantyActive ? "" : "opacity-50"}`}>
          <input type="checkbox" className="size-4 accent-brand-600" checked={!!f.is_warranty_claim} disabled={disabled || !warrantyActive}
            onChange={(e) => set("is_warranty_claim", e.target.checked)} />
          <ShieldCheck className="size-4 text-brand-600" />
          ادعای گرانتی (ترمیم رایگان تحت گرانتی)
        </label>
        {fe("warranty_id") && <p className="md:col-span-2 text-xs text-red-600">{fe("warranty_id")}</p>}
        <Field label="شرح مشکل (گفته مشتری)" required error={fe("problem")} className="md:col-span-2">
          <Textarea value={f.problem ?? ""} onChange={(e) => set("problem", e.target.value)} disabled={disabled} />
        </Field>
        <Field label="تاریخ دریافت" required><DateInput value={f.received_date} onChange={(v) => set("received_date", v)} disabled={disabled} /></Field>
        <Field label="تاریخ وعده تحویل"><DateInput value={f.promised_date} onChange={(v) => set("promised_date", v)} allowEmpty disabled={disabled} /></Field>
        <Field label="وضعیت">
          <Select value={f.status ?? "received"} onChange={(e) => set("status", e.target.value)} disabled={disabled}>
            {Object.entries(SERVICE_STATUS).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
          </Select>
        </Field>
        <Field label="تخنیکار">
          <Select value={f.technician_id ?? ""} onChange={(e) => set("technician_id", e.target.value || null)} disabled={disabled}>
            <option value="">— تعیین نشده —</option>
            {techs.map((t) => <option key={t.id} value={t.id}>{t.full_name}</option>)}
          </Select>
        </Field>
        {order && <>
          <Field label="تشخیص تخنیکار" className="md:col-span-2"><Textarea value={f.diagnosis ?? ""} onChange={(e) => set("diagnosis", e.target.value)} disabled={disabled} /></Field>
          <Field label="کار انجام شده" className="md:col-span-2"><Textarea value={f.work_done ?? ""} onChange={(e) => set("work_done", e.target.value)} disabled={disabled} /></Field>
        </>}
        <Field label="اجرت کار" error={fe("labor_cost")}><MoneyInput value={f.labor_cost} onChange={(v) => set("labor_cost", v ?? 0)} disabled={disabled} /></Field>
        <Field label="قیمت پرزه‌جات" error={fe("parts_cost")}><MoneyInput value={f.parts_cost} onChange={(v) => set("parts_cost", v ?? 0)} disabled={disabled} /></Field>
        <div className="md:col-span-2 flex justify-between rounded-lg bg-brand-50 p-3 font-semibold">
          <span>مجموع هزینه {f.is_warranty_claim && <span className="text-xs font-normal text-brand-700">(تحت گرانتی معمولاً صفر)</span>}</span>
          <span>{formatMoney(total)}</span>
        </div>
        {f.status === "delivered" && <Field label="تاریخ تحویل"><DateInput value={f.delivered_date ?? todayIso()} onChange={(v) => set("delivered_date", v)} disabled={disabled} /></Field>}
        <Field label="یادداشت" className="md:col-span-2"><Input value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} disabled={disabled} /></Field>
      </div>
      {!disabled && (
        <div className="flex gap-2">
          <Button variant="primary" loading={busy} onClick={save}>{order ? "ذخیره تغییرات" : "ثبت سفارش سرویس"}</Button>
          {onCancel && <Button onClick={onCancel}>انصراف</Button>}
        </div>
      )}
    </div>
  );
}
