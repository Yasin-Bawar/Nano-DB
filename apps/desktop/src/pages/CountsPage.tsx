import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowRight, ClipboardList, Plus, Trash2, X } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate } from "../lib/format";
import { COUNT_STATUS, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { NumberInput, PartPicker, type PartOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Button, Card, EmptyState, ErrorBox, InfoRow, PageHeader, Spinner, StatusBadge } from "../components/ui";

export default function CountsPage() {
  const navigate = useNavigate();
  const toast = useToast();
  const { data, loading, error, reload } = useRpc<{ rows: any[] }>("counts.list", { limit: 200 });

  const start = async () => {
    try {
      const c = await rpc<{ id: string; doc_no: string }>("counts.create", {});
      toast.success(`شمارش ${c.doc_no} شروع شد`);
      reload();
      navigate(`/counts/${c.id}`);
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title="شمارش انبار"
        subtitle="شمارش قفسه‌ها و تصحیح موجودی بر اساس آن"
        actions={
          <Button variant="primary" icon={<Plus className="size-4" />} onClick={start}>
            شمارش جدید
          </Button>
        }
      />
      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/counts/${r.id}`)}
        empty="شمارشی ثبت نشده"
        columns={[
          { key: "doc_no", header: "شماره", render: (r) => <span className="ltr text-xs font-medium">{r.doc_no}</span> },
          { key: "count_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.count_date) },
          { key: "location_name", header: "محل", render: (r) => r.location_name ?? "—" },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={COUNT_STATUS} value={r.status} /> },
          { key: "line_count", header: "سطرها", align: "end", render: (r) => faDigits(r.line_count) },
          {
            key: "diff_count",
            header: "اختلاف",
            align: "end",
            render: (r) =>
              r.diff_count > 0 ? <span className="num font-semibold text-amber-700">{faDigits(r.diff_count)}</span> : "—",
          },
          { key: "note", header: "یادداشت", render: (r) => <span className="text-xs text-slate-500">{r.note ?? "—"}</span> },
        ]}
      />
      {!loading && data?.rows.length === 0 && (
        <EmptyState icon={<ClipboardList className="size-8" />} title="هنوز شمارشی انجام نشده">
          با «شمارش جدید» یک برگه باز کنید، قفسه‌ها را بشمارید و در آخر آن را ثبت کنید تا اختلاف‌ها به صورت حرکت تصحیح در
          دفتر انبار ثبت شود.
        </EmptyState>
      )}
    </div>
  );
}

/**
 * One count sheet.
 *
 * While it is open the figures are only written down — nothing about stock
 * changes, so counting can be interrupted and checked. Posting turns the
 * differences into a single correction document in the ledger.
 */
export function CountSheetPage() {
  const { id = "" } = useParams();
  const toast = useToast();
  const [posting, setPosting] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const { data, loading, error, reload } = useRpc<{ count: any; items: any[] }>("counts.get", { id });

  if (loading && !data) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const { count: c, items } = data;
  const open = c.status === "open";
  const diffs = items.filter((i) => i.counted_qty !== i.on_hand);

  const addPart = async (p: PartOption) => {
    try {
      // Seeded with what the ledger says, so an agreeing shelf needs no typing
      // — the store keeper only changes the ones that differ.
      await rpc("counts.save_item", { row: { count_id: id, part_id: p.id, counted_qty: p.on_hand ?? 0 } });
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  const setCounted = async (partId: string, qty: number) => {
    try {
      await rpc("counts.save_item", { row: { count_id: id, part_id: partId, counted_qty: qty } });
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  const post = async () => {
    try {
      const r = await rpc<{ corrections: number }>("counts.post", { id });
      toast.success(
        r.corrections === 0 ? "شمارش ثبت شد؛ اختلافی نبود" : `شمارش ثبت شد و ${faDigits(r.corrections)} اختلاف تصحیح شد`,
      );
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  const cancel = async () => {
    try {
      await rpc("counts.cancel", { id });
      toast.success("شمارش لغو شد");
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <StatusBadge map={COUNT_STATUS} value={c.status} />
            <span className="ltr">{c.doc_no}</span>
          </span>
        }
        subtitle={
          <Link to="/counts" className="flex items-center gap-1 text-brand-700 hover:underline">
            <ArrowRight className="size-3.5" />
            شمارش انبار
          </Link>
        }
        actions={
          open && (
            <>
              <Button
                variant="primary"
                disabled={items.length === 0}
                onClick={() => setPosting(true)}
                icon={<ClipboardList className="size-4" />}
              >
                ثبت شمارش
              </Button>
              <Button variant="danger" icon={<X className="size-4" />} onClick={() => setCancelling(true)}>
                لغو
              </Button>
            </>
          )
        }
      />

      <div className="grid gap-4 lg:grid-cols-4">
        <Card title="مشخصات">
          <InfoRow label="محل">{c.location_name ?? "—"}</InfoRow>
          <InfoRow label="تاریخ">{formatDate(c.count_date)}</InfoRow>
          <InfoRow label="سطرها">{faDigits(items.length)}</InfoRow>
          <InfoRow label="اختلاف">
            {diffs.length > 0 ? <span className="font-semibold text-amber-700">{faDigits(diffs.length)}</span> : "ندارد"}
          </InfoRow>
          {c.posted_doc_id && (
            <InfoRow label="سند تصحیح">
              <Link to={`/movements/${c.posted_doc_id}`} className="text-brand-700 hover:underline">
                مشاهده
              </Link>
            </InfoRow>
          )}
          {c.note && <p className="mt-3 whitespace-pre-line text-sm leading-7 text-slate-600">{c.note}</p>}
          {open && (
            <p className="mt-3 rounded-lg bg-slate-50 p-3 text-xs leading-6 text-slate-600">
              تا وقتی شمارش ثبت نشود، موجودی تغییر نمی‌کند. با ثبت، فقط اختلاف‌ها به صورت یک سند تصحیح در دفتر انبار ثبت
              می‌شود.
            </p>
          )}
        </Card>

        <Card title="سطرهای شمارش" className="lg:col-span-3" padded={false}>
          {open && (
            <div className="border-b border-slate-100 p-3">
              <PartPicker onPick={addPart} placeholder="قطعه را برای شمارش اضافه کنید یا بارکد بخوانید..." autoFocus />
            </div>
          )}
          {items.length === 0 ? (
            <p className="p-5 text-center text-sm text-slate-400">هنوز قطعه‌ای به این شمارش اضافه نشده است.</p>
          ) : (
            <table className="w-full text-sm">
              <thead className="bg-slate-50 text-xs text-slate-500">
                <tr>
                  <th className="px-4 py-2 text-start font-medium">قطعه</th>
                  <th className="px-4 py-2 text-start font-medium">محل</th>
                  <th className="px-4 py-2 text-end font-medium">موجودی سیستم</th>
                  <th className="px-4 py-2 text-end font-medium">شمرده شده</th>
                  <th className="px-4 py-2 text-end font-medium">اختلاف</th>
                  {open && <th className="w-10" />}
                </tr>
              </thead>
              <tbody>
                {items.map((i) => {
                  const diff = i.counted_qty - i.on_hand;
                  return (
                    <tr key={i.id} className="border-t border-slate-100">
                      <td className="px-4 py-2">
                        <Link to={`/parts/${i.part_id}`} className="font-medium text-brand-700 hover:underline">
                          {i.part_name}
                        </Link>
                        <div className="ltr text-xs text-slate-400">{i.sku ?? ""}</div>
                      </td>
                      <td className="ltr px-4 py-2 text-xs">{i.storage_location ?? "—"}</td>
                      <td className="num px-4 py-2 text-end text-slate-500">
                        {faDigits(i.on_hand)} <span className="text-xs text-slate-400">{UNITS[i.unit] ?? ""}</span>
                      </td>
                      <td className="px-4 py-2 text-end">
                        {open ? (
                          <NumberInput
                            value={i.counted_qty}
                            onChange={(v) => setCounted(i.part_id, v ?? 0)}
                            min={0}
                            className="w-24"
                          />
                        ) : (
                          <span className="num font-semibold">{faDigits(i.counted_qty)}</span>
                        )}
                      </td>
                      <td className="px-4 py-2 text-end">
                        {diff === 0 ? (
                          <span className="text-slate-400">—</span>
                        ) : (
                          <span className={diff > 0 ? "num font-semibold text-emerald-700" : "num font-semibold text-red-700"}>
                            {diff > 0 ? "+" : "−"}
                            {faDigits(Math.abs(diff))}
                          </span>
                        )}
                      </td>
                      {open && (
                        <td className="px-4 py-2">
                          <button
                            className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                            title="حذف سطر"
                            onClick={async () => {
                              try {
                                await rpc("counts.delete_item", { id: i.id });
                                reload();
                              } catch (e) {
                                toast.error((e as ApiError).message);
                              }
                            }}
                          >
                            <Trash2 className="size-3.5" />
                          </button>
                        </td>
                      )}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </Card>
      </div>

      <ConfirmDialog
        open={posting}
        title="ثبت شمارش"
        message={
          diffs.length === 0
            ? "هیچ اختلافی با موجودی سیستم نیست. شمارش بسته می‌شود و سند تصحیحی ساخته نمی‌شود."
            : `${faDigits(diffs.length)} قطعه با موجودی سیستم اختلاف دارد. با ثبت، یک سند تصحیح در دفتر انبار ساخته می‌شود و موجودی برابر شمارش می‌شود. این کار برگشت‌پذیر نیست.`
        }
        confirmLabel="ثبت شمارش"
        onClose={() => setPosting(false)}
        onConfirm={post}
      />
      <ConfirmDialog
        open={cancelling}
        title="لغو شمارش"
        message="این برگه شمارش لغو می‌شود. موجودی تغییر نمی‌کند و سطرهای نوشته‌شده برای سابقه می‌مانند."
        confirmLabel="لغو شمارش"
        danger
        onClose={() => setCancelling(false)}
        onConfirm={cancel}
      />
    </div>
  );
}
