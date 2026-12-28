import { useEffect, useState } from "react";
import { Save } from "lucide-react";
import { ApiError, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { ITEM_KINDS, PART_PURPOSES, UNITS } from "../lib/labels";
import { Modal } from "../components/Modal";
import { ModelInput, MoneyInput, NumberInput } from "../components/inputs";
import { Button, ErrorBox, Field, Input, Select, Textarea } from "../components/ui";

export interface PartRow {
  id?: string;
  code?: string;
  item_kind?: string | null;
  purpose?: string | null;
  sale_price?: number | null;
  wholesale_price?: number | null;
  sku?: string | null;
  name_fa?: string | null;
  name_en?: string | null;
  barcode?: string | null;
  category_id?: string | null;
  brand_id?: string | null;
  compatible_models?: string | null;
  description?: string | null;
  unit?: string | null;
  pack_qty?: number | null;
  min_stock?: number | null;
  storage_location?: string | null;
  last_cost?: number | null;
  active?: boolean;
  notes?: string | null;
}

const EMPTY: PartRow = { unit: "piece", pack_qty: 1, min_stock: 0, active: true, item_kind: "part", purpose: "shop" };

/**
 * One part, created or edited.
 *
 * Deliberately has no quantity field: stock only ever changes by recording a
 * movement, so there is nothing here to type a balance into.
 */
export default function PartForm({
  open,
  part,
  onClose,
  onSaved,
}: {
  open: boolean;
  part?: PartRow | null;
  onClose: () => void;
  onSaved: (p: PartRow) => void;
}) {
  const [f, setF] = useState<PartRow>(EMPTY);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const categories = useRpc<any[]>("categories.list", {}, open);
  const brands = useRpc<any[]>("brands.list", {}, open);

  useEffect(() => {
    if (open) {
      // A part created from a screen inherits that screen's purpose, so the
      // clerk does not have to remember to set it.
      setF(part ? { ...EMPTY, ...part } : EMPTY);
      setErr(null);
    }
  }, [open, part]);

  const set = <K extends keyof PartRow>(k: K, v: PartRow[K]) => setF((s) => ({ ...s, [k]: v }));
  const fieldError = (name: string) => (err?.field === name ? err.message : null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const row: PartRow = {
        ...f,
        // The core normalises these, but sending empty strings instead of null
        // would make "no barcode" collide with another part's "no barcode".
        item_kind: f.item_kind ?? "part",
        purpose: f.purpose ?? "shop",
        sku: f.sku?.trim() || null,
        barcode: f.barcode?.trim() || null,
        category_id: f.category_id || null,
        brand_id: f.brand_id || null,
      };
      onSaved(await rpc<PartRow>("parts.save", { row }));
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} size="xl" title={part?.id ? `ویرایش ${part.name_fa ?? "قطعه"}` : "قطعه جدید"}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <div className="grid gap-4 md:grid-cols-2">
          <Field label="نام قطعه (دری)" required error={fieldError("name_fa")}>
            <Input autoFocus value={f.name_fa ?? ""} onChange={(e) => set("name_fa", e.target.value)} />
          </Field>
          <Field label="نام انگلیسی" hint="برای جستجو و فهرست تأمین‌کننده">
            <Input value={f.name_en ?? ""} onChange={(e) => set("name_en", e.target.value)} className="ltr text-left" />
          </Field>
          <Field label="کود/نمبر پرزه" required hint="همان شماره‌ای که در فهرست تأمین‌کننده است" error={fieldError("sku")}>
            <Input value={f.sku ?? ""} onChange={(e) => set("sku", e.target.value)} className="ltr text-left" />
          </Field>
          <Field label="بارکد" hint="با دستگاه بارکدخوان بخوانید یا تایپ کنید" error={fieldError("barcode")}>
            <Input value={f.barcode ?? ""} onChange={(e) => set("barcode", e.target.value)} className="ltr text-left" />
          </Field>
          <Field label="دسته‌بندی">
            <Select value={f.category_id ?? ""} onChange={(e) => set("category_id", e.target.value)}>
              <option value="">— انتخاب نشده —</option>
              {(categories.data ?? []).map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name_fa}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="برند">
            <Select value={f.brand_id ?? ""} onChange={(e) => set("brand_id", e.target.value)}>
              <option value="">— انتخاب نشده —</option>
              {(brands.data ?? []).map((b) => (
                <option key={b.id} value={b.id}>
                  {b.name}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="کاربرد" required hint="تعیین می‌کند در کدام صفحه دیده شود" error={fieldError("purpose")}>
            <Select value={f.purpose ?? "shop"} onChange={(e) => set("purpose", e.target.value)}>
              {Object.entries(PART_PURPOSES).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="نوع ردیف" hint="موترسایکل ساخته‌شده هم مثل پرزه در انبار شمرده می‌شود" error={fieldError("item_kind")}>
            <Select value={f.item_kind ?? "part"} onChange={(e) => set("item_kind", e.target.value)}>
              {Object.entries(ITEM_KINDS).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="قیمت فروش پرچون" hint="برای مشتری عادی" error={fieldError("sale_price")}>
            <MoneyInput value={f.sale_price ?? null} onChange={(v) => set("sale_price", v)} />
          </Field>
          <Field
            label="قیمت فروش عمده"
            hint="برای دکاندار و ترمیم‌کار. خالی بماند، همان قیمت پرچون گرفته می‌شود."
            error={fieldError("wholesale_price")}
          >
            <MoneyInput value={f.wholesale_price ?? null} onChange={(v) => set("wholesale_price", v)} />
          </Field>
          <Field label="واحد" error={fieldError("unit")}>
            <Select value={f.unit ?? "piece"} onChange={(e) => set("unit", e.target.value)}>
              {Object.entries(UNITS).map(([k, label]) => (
                <option key={k} value={k}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field
            label="تعداد در بسته"
            hint="اگر بسته‌ای خریداری و دانه‌ای توزیع می‌شود، تعداد دانه در یک بسته"
            error={fieldError("pack_qty")}
          >
            <NumberInput value={f.pack_qty ?? 1} onChange={(v) => set("pack_qty", v ?? 1)} min={1} />
          </Field>
          <Field label="حد اقل موجودی" hint="اگر موجودی به این عدد برسد هشدار داده می‌شود؛ ۰ یعنی بدون هشدار" error={fieldError("min_stock")}>
            <NumberInput value={f.min_stock ?? 0} onChange={(v) => set("min_stock", v ?? 0)} min={0} />
          </Field>
          <Field label="محل نگهداری در انبار" hint="مثلاً «قفسه A-3»">
            <Input value={f.storage_location ?? ""} onChange={(e) => set("storage_location", e.target.value)} />
          </Field>
          <Field label="آخرین قیمت خرید" hint="فقط به عنوان پیشنهاد در رسید؛ ارزش‌گذاری از دفتر انبار محاسبه می‌شود">
            <MoneyInput value={f.last_cost ?? null} onChange={(v) => set("last_cost", v)} />
          </Field>
          <Field label="وضعیت">
            <Select value={f.active === false ? "0" : "1"} onChange={(e) => set("active", e.target.value === "1")}>
              <option value="1">فعال</option>
              <option value="0">غیرفعال (در فهرست نشان داده نمی‌شود)</option>
            </Select>
          </Field>
          <Field
            label="مدل‌های سازگار"
            hint="مدل موترسایکل یا سکوتر، با کامه جدا شود. از مدل‌های ثبت‌شده انتخاب کنید تا املای یکسان بماند."
            className="md:col-span-2"
          >
            <ModelInput value={f.compatible_models ?? ""} onChange={(v) => set("compatible_models", v)} />
          </Field>
          <Field label="توضیحات" className="md:col-span-2">
            <Textarea value={f.description ?? ""} onChange={(e) => set("description", e.target.value)} />
          </Field>
        </div>
        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} icon={<Save className="size-4" />}>
            ذخیره
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}
