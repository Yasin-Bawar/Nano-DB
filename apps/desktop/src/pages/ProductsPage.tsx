import { useEffect, useState } from "react";
import { PackagePlus, Plus } from "lucide-react";
import { useRpc, useDebounced } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { formatDateTime, formatMoney, formatNumber } from "../lib/format";
import { STOCK_REASONS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { MoneyInput, NumberInput, SearchInput } from "../components/inputs";
import { Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, ErrorBox, Field, Input, PageHeader, Select } from "../components/ui";

function ProductForm({ open, product, onClose, onSaved }: { open: boolean; product: any | null; onClose: () => void; onSaved: () => void }) {
  const { can } = useAuth();
  const toast = useToast();
  const [f, setF] = useState<any>({});
  const [opening, setOpening] = useState<number | null>(null);
  const [movements, setMovements] = useState<any[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    setErr(null);
    setOpening(null);
    setF(product ?? { active: true, unit: "عدد", min_stock: 2 });
    if (product) rpc<any[]>("products.movements", { product_id: product.id }).then(setMovements);
    else setMovements([]);
  }, [open, product]);
  const set = (k: string, v: any) => setF((s: any) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      const keys = ["sku", "name", "category", "unit", "purchase_price", "sale_price", "min_stock", "active", "notes"];
      const row: any = Object.fromEntries(keys.filter((k) => k in f).map((k) => [k, f[k] === "" ? null : f[k]]));
      if (product) row.id = product.id;
      await rpc("products.save", { row, opening_stock: opening ?? 0 });
      toast.success("جنس ذخیره شد");
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  const editable = can("inventory.edit");
  return (
    <Modal open={open} onClose={onClose} size="lg" title={product ? product.name : "جنس جدید (پرزه / لوازم)"}
      footer={editable ? <><Button variant="primary" loading={busy} onClick={save}>ذخیره</Button><Button onClick={onClose}>انصراف</Button></> : <Button onClick={onClose}>بستن</Button>}>
      <div className="grid gap-4 md:grid-cols-3">
        {err && !err.field && <div className="md:col-span-3"><ErrorBox message={err.message} /></div>}
        <Field label="نام جنس" required error={fe("name")} className="md:col-span-2"><Input value={f.name ?? ""} onChange={(e) => set("name", e.target.value)} disabled={!editable} /></Field>
        <Field label="کد / بارکد" error={fe("sku")}><Input value={f.sku ?? ""} onChange={(e) => set("sku", e.target.value)} className="ltr text-left" disabled={!editable} /></Field>
        <Field label="دسته‌بندی"><Input value={f.category ?? ""} onChange={(e) => set("category", e.target.value)} placeholder="چارجر، تایر، کلاه ایمنی..." disabled={!editable} /></Field>
        <Field label="واحد"><Input value={f.unit ?? ""} onChange={(e) => set("unit", e.target.value)} disabled={!editable} /></Field>
        <Field label="حداقل موجودی" hint="هشدار کم‌موجودی"><NumberInput value={f.min_stock} onChange={(v) => set("min_stock", v)} /></Field>
        {can("inventory.view_cost") && <Field label="قیمت خرید" error={fe("purchase_price")}><MoneyInput value={f.purchase_price} onChange={(v) => set("purchase_price", v)} disabled={!editable} /></Field>}
        <Field label="قیمت فروش" required error={fe("sale_price")}><MoneyInput value={f.sale_price} onChange={(v) => set("sale_price", v)} disabled={!editable} /></Field>
        {!product && <Field label="موجودی اولیه"><NumberInput value={opening} onChange={setOpening} /></Field>}
        <Field label="وضعیت">
          <Select value={f.active ? "1" : "0"} onChange={(e) => set("active", e.target.value === "1")} disabled={!editable}>
            <option value="1">فعال</option>
            <option value="0">غیرفعال</option>
          </Select>
        </Field>
      </div>
      {product && (
        <div className="mt-5">
          <div className="mb-2 text-sm font-semibold text-slate-700">گردش موجودی</div>
          <div className="max-h-64 overflow-y-auto">
            <DataTable rows={movements} columns={[
              { key: "created_at", header: "زمان", render: (r) => formatDateTime(r.created_at) },
              { key: "reason", header: "دلیل", render: (r) => STOCK_REASONS[r.reason] ?? r.reason },
              { key: "quantity", header: "تعداد", align: "end", render: (r) => <span className={r.quantity < 0 ? "text-red-600 num" : "text-emerald-700 num"}>{formatNumber(r.quantity)}</span> },
              { key: "user_name", header: "کاربر" },
              { key: "note", header: "یادداشت" },
            ]} />
          </div>
        </div>
      )}
    </Modal>
  );
}

function AdjustStock({ product, onClose, onSaved }: { product: any | null; onClose: () => void; onSaved: () => void }) {
  const toast = useToast();
  const [qty, setQty] = useState<number | null>(null);
  const [reason, setReason] = useState("purchase");
  const [cost, setCost] = useState<number | null>(null);
  const [note, setNote] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { setQty(null); setNote(""); setErr(null); setReason("purchase"); setCost(product?.purchase_price ?? null); }, [product]);
  const negative = reason === "damage" || (reason === "adjustment" && (qty ?? 0) < 0);
  const save = async () => {
    setBusy(true);
    try {
      const q = Math.abs(qty ?? 0) * (reason === "damage" ? -1 : 1) * (reason === "adjustment" && (qty ?? 0) < 0 ? -1 : 1);
      await rpc("products.adjust_stock", { product_id: product.id, quantity: q, reason, unit_cost: cost, note });
      toast.success("موجودی به‌روز شد");
      onSaved();
    } catch (e: any) {
      setErr(e.message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open={!!product} onClose={onClose} size="sm" title={`تغییر موجودی: ${product?.name ?? ""}`}
      footer={<><Button variant="primary" loading={busy} onClick={save} disabled={!qty}>ثبت</Button><Button onClick={onClose}>انصراف</Button></>}>
      <div className="space-y-4">
        <ErrorBox message={err} />
        <div className="text-sm text-slate-600">موجودی فعلی: <b className="num">{formatNumber(product?.stock)}</b></div>
        <Field label="نوع تغییر">
          <Select value={reason} onChange={(e) => setReason(e.target.value)}>
            <option value="purchase">خرید (افزایش)</option>
            <option value="return">مسترد از مشتری (افزایش)</option>
            <option value="damage">خرابی / مفقودی (کاهش)</option>
            <option value="adjustment">اصلاح شمارش (+ یا −)</option>
          </Select>
        </Field>
        <Field label="تعداد" hint={reason === "adjustment" ? "برای کاهش عدد منفی وارد کنید" : undefined}><NumberInput value={qty} onChange={setQty} /></Field>
        {reason === "purchase" && <Field label="قیمت خرید هر واحد"><MoneyInput value={cost} onChange={setCost} /></Field>}
        <Field label="یادداشت"><Input value={note} onChange={(e) => setNote(e.target.value)} /></Field>
        {negative && <p className="text-xs text-amber-700">موجودی کاهش می‌یابد.</p>}
      </div>
    </Modal>
  );
}

export default function ProductsPage() {
  const { can } = useAuth();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("");
  const [edit, setEdit] = useState<{ product: any | null } | null>(null);
  const [adjust, setAdjust] = useState<any | null>(null);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<any[]>("products.list", { q: dq, status, limit: 2000 });
  return (
    <div>
      <PageHeader
        title="پرزه‌جات و لوازم"
        subtitle={data ? `${formatNumber(data.length)} قلم` : undefined}
        actions={<>
          <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-40">
            <option value="">همه</option>
            <option value="active">فعال</option>
            <option value="low">کم‌موجود</option>
          </Select>
          <SearchInput value={q} onChange={setQ} placeholder="نام، کد یا دسته..." />
          {can("inventory.edit") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEdit({ product: null })}>جنس جدید</Button>}
        </>}
      />
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={(r) => setEdit({ product: r })} columns={[
        { key: "sku", header: "کد", render: (r) => <span className="ltr text-xs">{r.sku ?? "—"}</span> },
        { key: "name", header: "نام", render: (r) => <span className="font-medium">{r.name}{!r.active && <span className="ms-2"><Badge>غیرفعال</Badge></span>}</span> },
        { key: "category", header: "دسته" },
        { key: "sale_price", header: "قیمت فروش", align: "end", render: (r) => formatMoney(r.sale_price) },
        { key: "stock", header: "موجودی", align: "end", render: (r) => <span className={r.stock <= (r.min_stock ?? 0) ? "font-bold text-red-600 num" : "font-semibold num"}>{formatNumber(r.stock)} {r.unit ?? ""}</span> },
        ...(can("inventory.edit") ? [{ key: "actions", header: "", sortable: false, render: (r: any) => (
          <Button size="sm" variant="ghost" icon={<PackagePlus className="size-4" />} onClick={(e) => { e.stopPropagation(); setAdjust(r); }}>موجودی</Button>
        ) }] : []),
      ]} />
      <ProductForm open={!!edit} product={edit?.product ?? null} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); reload(); }} />
      <AdjustStock product={adjust} onClose={() => setAdjust(null)} onSaved={() => { setAdjust(null); reload(); }} />
    </div>
  );
}
