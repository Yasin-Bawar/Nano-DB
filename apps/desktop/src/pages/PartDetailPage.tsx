import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowRight, Barcode, Pencil, Plus, Trash2 } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDateTime, formatMoney } from "../lib/format";
import { LOCATION_KINDS, STOCK_STATE, UNITS } from "../lib/labels";
import { ConfirmDialog, Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, ErrorBox, Field, InfoRow, Input, PageHeader, Spinner, StatusBadge } from "../components/ui";
import LabelPrintButton from "../components/LabelPrintButton";
import PartForm, { type PartRow } from "./PartForm";

function stockState(on_hand: number, min_stock: number | null) {
  if (on_hand <= 0) return "out";
  if ((min_stock ?? 0) > 0 && on_hand <= (min_stock ?? 0)) return "low";
  return "ok";
}

/** Add one more barcode to a part: the carton, a supplier's own label. */
function BarcodeModal({ partId, open, onClose, onSaved }: { partId: string; open: boolean; onClose: () => void; onSaved: () => void }) {
  const [barcode, setBarcode] = useState("");
  const [label, setLabel] = useState("");
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      await rpc("parts.save_barcode", { row: { part_id: partId, barcode, label: label || null } });
      setBarcode("");
      setLabel("");
      onSaved();
      onClose();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal open={open} onClose={onClose} title="بارکد اضافی">
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <Field label="بارکد" required hint="با دستگاه بارکدخوان بخوانید" error={err?.field === "barcode" ? err.message : null}>
          <Input autoFocus value={barcode} onChange={(e) => setBarcode(e.target.value)} className="ltr text-left" />
        </Field>
        <Field label="توضیح" hint="مثلاً «کارتن ۱۲ عددی»">
          <Input value={label} onChange={(e) => setLabel(e.target.value)} />
        </Field>
        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={!barcode.trim()}>
            افزودن
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}

export default function PartDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [addingBarcode, setAddingBarcode] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const { data, loading, error, reload } = useRpc<{
    part: any;
    barcodes: any[];
    by_location: any[];
    attachments: any[];
  }>("parts.get", { id });

  if (loading && !data) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const p = data.part as PartRow & { on_hand: number; code: string; category_name?: string; brand_name?: string };

  const remove = async () => {
    try {
      await rpc("parts.delete", { id });
      toast.success("قطعه حذف شد");
      navigate("/parts");
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            {p.name_fa}
            {p.active === false && <Badge tone="slate">غیرفعال</Badge>}
          </span>
        }
        subtitle={
          <span className="flex flex-wrap items-center gap-2">
            <Link to="/parts" className="flex items-center gap-1 text-brand-700 hover:underline">
              <ArrowRight className="size-3.5" />
              فهرست قطعات
            </Link>
            · <span className="ltr">{p.code}</span>
            {p.sku && <>· کود پرزه <span className="ltr">{p.sku}</span></>}
          </span>
        }
        actions={
          <>
            {/* First thing wanted after adding a part: a sticker for the bin. */}
            <LabelPrintButton ids={[id]} variant="primary" />
            {can("parts.edit") && (
              <>
                <Button icon={<Pencil className="size-4" />} onClick={() => setEditing(true)}>
                  ویرایش
                </Button>
                <Button variant="danger" icon={<Trash2 className="size-4" />} onClick={() => setConfirmDelete(true)}>
                  حذف
                </Button>
              </>
            )}
          </>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="موجودی" className="lg:col-span-1">
          <div className="mb-3 flex items-baseline gap-2">
            <span className="num text-3xl font-bold text-ink">{faDigits(p.on_hand)}</span>
            <span className="text-sm text-slate-500">{UNITS[p.unit ?? "piece"] ?? ""}</span>
            <span className="ms-auto">
              <StatusBadge map={STOCK_STATE} value={stockState(p.on_hand, p.min_stock ?? null)} />
            </span>
          </div>
          {/* Where the pieces are: the store house and the shop side by side.
              Both come from the same ledger, so the two always add up. */}
          {data.by_location.map((l) => (
            <InfoRow key={l.location_id} label={`${l.location_name} (${LOCATION_KINDS[l.kind] ?? l.kind})`}>
              <span className="num font-medium">{faDigits(l.on_hand)}</span>
            </InfoRow>
          ))}
          <InfoRow label="حد اقل موجودی">{p.min_stock ? faDigits(p.min_stock) : "تعیین نشده"}</InfoRow>
          <p className="mt-3 text-xs leading-6 text-slate-500">
            موجودی از جمع حرکات دفتر انبار محاسبه می‌شود و مستقیماً قابل تغییر نیست؛ هر تغییر باید یک حرکت ثبت‌شده داشته باشد.
          </p>
        </Card>

        <Card title="مشخصات" className="lg:col-span-2">
          <div className="grid gap-x-8 md:grid-cols-2">
            <div>
              <InfoRow label="نام انگلیسی">{p.name_en ?? "—"}</InfoRow>
              <InfoRow label="دسته‌بندی">{p.category_name ?? "—"}</InfoRow>
              <InfoRow label="برند">{p.brand_name ?? "—"}</InfoRow>
              <InfoRow label="واحد">{UNITS[p.unit ?? "piece"] ?? "—"}</InfoRow>
              <InfoRow label="تعداد در بسته">{faDigits(p.pack_qty ?? 1)}</InfoRow>
            </div>
            <div>
              <InfoRow label="محل نگهداری">{p.storage_location ? <span className="ltr">{p.storage_location}</span> : "—"}</InfoRow>
              <InfoRow label="بارکد اصلی">{p.barcode ? <span className="ltr">{p.barcode}</span> : "—"}</InfoRow>
              <InfoRow label="آخرین قیمت خرید">{p.last_cost ? formatMoney(p.last_cost) : "—"}</InfoRow>
              <InfoRow label="قیمت فروش پرچون">{p.sale_price ? formatMoney(p.sale_price) : "—"}</InfoRow>
              <InfoRow label="قیمت فروش عمده">
                {p.wholesale_price ? formatMoney(p.wholesale_price) : p.sale_price ? "همان پرچون" : "—"}
              </InfoRow>
              <InfoRow label="مدل‌های سازگار">{p.compatible_models ?? "—"}</InfoRow>
            </div>
          </div>
          {p.description && <p className="mt-3 whitespace-pre-line text-sm leading-7 text-slate-600">{p.description}</p>}
        </Card>

        <Card
          title={
            <span className="flex items-center gap-2">
              <Barcode className="size-5 text-brand-600" />
              بارکدهای اضافی
            </span>
          }
          actions={
            can("parts.edit") && (
              <Button size="sm" icon={<Plus className="size-3.5" />} onClick={() => setAddingBarcode(true)}>
                افزودن
              </Button>
            )
          }
          className="lg:col-span-3"
        >
          {data.barcodes.length === 0 ? (
            <p className="text-sm text-slate-500">
              بارکد اضافی ثبت نشده. اگر این قطعه در کارتن یا بسته با بارکد دیگری هم می‌آید، آن را اینجا اضافه کنید تا
              بارکدخوان هر دو را پیدا کند.
            </p>
          ) : (
            <ul className="divide-y divide-slate-100">
              {data.barcodes.map((b) => (
                <li key={b.id} className="flex items-center gap-3 py-2 text-sm">
                  <span className="ltr font-medium">{b.barcode}</span>
                  <span className="text-slate-500">{b.label ?? ""}</span>
                  {can("parts.edit") && (
                    <button
                      className="ms-auto rounded p-1 text-slate-400 hover:bg-red-50 hover:text-red-600"
                      title="حذف بارکد"
                      onClick={async () => {
                        try {
                          await rpc("parts.delete_barcode", { id: b.id });
                          reload();
                        } catch (e) {
                          toast.error((e as ApiError).message);
                        }
                      }}
                    >
                      <Trash2 className="size-3.5" />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>

      <p className="mt-4 text-xs text-slate-400">
        ثبت شده در {formatDateTime((p as any).created_at)}
      </p>

      <PartForm
        open={editing}
        part={p}
        onClose={() => setEditing(false)}
        onSaved={() => {
          setEditing(false);
          reload();
          toast.success("قطعه ذخیره شد");
        }}
      />
      <BarcodeModal partId={id} open={addingBarcode} onClose={() => setAddingBarcode(false)} onSaved={reload} />
      <ConfirmDialog
        open={confirmDelete}
        title="حذف قطعه"
        message="این قطعه از فهرست حذف می‌شود. اگر سابقه حرکت انبار داشته باشد حذف نمی‌شود و باید آن را غیرفعال کنید."
        confirmLabel="حذف"
        danger
        onClose={() => setConfirmDelete(false)}
        onConfirm={remove}
      />
    </div>
  );
}
