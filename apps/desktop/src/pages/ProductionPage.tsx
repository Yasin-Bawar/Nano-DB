import { useEffect, useState } from "react";
import { Factory, Save, Trash2 } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatNumber, todayIso } from "../lib/format";
import { UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { Modal } from "../components/Modal";
import { DateInput, NumberInput, PartPicker, type PartOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Button, Card, EmptyState, ErrorBox, Field, PageHeader, Select, Textarea } from "../components/ui";

/**
 * The end-of-day report.
 *
 * The motorcycles arrive from China in pieces and the workers assemble them
 * here, so every evening the manager writes down what was used and how many
 * machines came out. Filing it takes parts out of the assembly store and puts
 * the finished machines into the store house, where a shop worker can collect
 * one.
 */
export default function ProductionPage() {
  const { can } = useAuth();
  const toast = useToast();
  const [filing, setFiling] = useState(false);
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));

  const today = useRpc<{ date: string; filed: boolean; doc: any }>("production.today");
  const list = useRpc<{ rows: any[]; total_built: number }>("production.list", {
    from: range.from,
    to: range.to,
    limit: 200,
  });

  return (
    <div>
      <PageHeader
        title="تولید روزانه"
        subtitle={list.data ? `${formatNumber(list.data.total_built)} موترسایکل در این بازه` : undefined}
        actions={
          can("production.record") && (
            <Button variant="primary" icon={<Factory className="size-4" />} onClick={() => setFiling(true)}>
              ثبت گزارش امروز
            </Button>
          )
        }
      />

      {/* The report must be filed every day, so a missing one is said out loud
          rather than left to be noticed a week later. */}
      {today.data && !today.data.filed && (
        <Card className="mb-4 border-amber-200 bg-amber-50">
          <div className="flex items-center gap-3 text-sm text-amber-900">
            <Factory className="size-5 shrink-0" />
            <span className="flex-1">گزارش تولید امروز ({formatDate(today.data.date)}) هنوز ثبت نشده است.</span>
            {can("production.record") && (
              <Button size="sm" variant="primary" onClick={() => setFiling(true)}>
                ثبت کنید
              </Button>
            )}
          </div>
        </Card>
      )}
      {today.data?.filed && (
        <Card className="mb-4">
          <div className="text-sm text-slate-600">
            گزارش امروز ثبت شده است: <span className="num font-semibold">{faDigits(today.data.doc.motorcycles_built)}</span>{" "}
            موترسایکل · <span className="ltr text-xs">{today.data.doc.doc_no}</span>
          </div>
        </Card>
      )}

      <div className="mb-4">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(pr, r) => {
            setPreset(pr);
            setRange(r);
          }}
        />
      </div>

      <ErrorBox message={list.error} />
      <DataTable
        loading={list.loading}
        rows={list.data?.rows}
        empty="گزارشی در این بازه نیست"
        columns={[
          { key: "doc_no", header: "شماره", render: (r) => <span className="ltr text-xs font-medium">{r.doc_no}</span> },
          { key: "doc_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.doc_date) },
          { key: "model_name", header: "مدل", render: (r) => r.model_name ?? "—" },
          {
            key: "motorcycles_built",
            header: "موترسایکل ساخته‌شده",
            align: "end",
            sortable: true,
            render: (r) => <span className="num font-bold">{faDigits(r.motorcycles_built)}</span>,
          },
          { key: "part_count", header: "اقلام مصرفی", align: "end", render: (r) => faDigits(r.part_count) },
          { key: "parts_used", header: "تعداد پرزه", align: "end", render: (r) => faDigits(r.parts_used) },
          { key: "note", header: "یادداشت", render: (r) => <span className="text-xs text-slate-500">{r.note ?? "—"}</span> },
        ]}
      />

      {!list.loading && list.data?.rows.length === 0 && (
        <EmptyState icon={<Factory className="size-8" />} title="هنوز گزارش تولیدی ثبت نشده">
          هر روز در پایان کار، پرزه‌هایی که مصرف شده و تعداد موترسایکل ساخته‌شده را ثبت کنید.
        </EmptyState>
      )}

      <ProductionForm
        open={filing}
        onClose={() => setFiling(false)}
        onSaved={() => {
          setFiling(false);
          today.reload();
          list.reload();
          toast.success("گزارش تولید ثبت شد");
        }}
      />
    </div>
  );
}

interface Line extends PartOption {
  qty: number;
}

function ProductionForm({ open, onClose, onSaved }: { open: boolean; onClose: () => void; onSaved: () => void }) {
  const [date, setDate] = useState<string | null>(todayIso());
  const [built, setBuilt] = useState<number | null>(null);
  const [model, setModel] = useState("");
  const [note, setNote] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  // Only motorcycles can be the thing that was built.
  const models = useRpc<{ rows: any[] }>("parts.list", { item_kind: "motorcycle", limit: 200 }, open);

  useEffect(() => {
    if (!open) return;
    setDate(todayIso());
    setBuilt(null);
    setNote("");
    setLines([]);
    setErr(null);
  }, [open]);

  // With one model there is nothing to choose.
  useEffect(() => {
    const rows = models.data?.rows ?? [];
    if (open && rows.length === 1) setModel(rows[0].id);
  }, [open, models.data]);

  const add = (p: PartOption) => setLines((ls) => (ls.some((l) => l.id === p.id) ? ls : [...ls, { ...p, qty: 1 }]));
  const patch = (id: string, qty: number) => setLines((ls) => ls.map((l) => (l.id === id ? { ...l, qty } : l)));
  const drop = (id: string) => setLines((ls) => ls.filter((l) => l.id !== id));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      await rpc("production.record", {
        doc_date: date,
        motorcycles_built: built ?? 0,
        motorcycle_part_id: model || null,
        note: note.trim() || null,
        lines: lines.map((l) => ({ part_id: l.id, qty: l.qty })),
      });
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const fieldError = (name: string) => (err?.field === name ? err.message : null);

  return (
    <Modal open={open} onClose={onClose} size="xl" title="گزارش تولید روزانه">
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />

        <div className="rounded-xl border border-slate-200">
          <div className="border-b border-slate-100 p-3">
            <PartPicker
              onPick={add}
              itemKind="part"
              placeholder="پرزه‌ای که مصرف شده را اضافه کنید یا بارکد بخوانید..."
              autoFocus
            />
            <p className="mt-2 text-xs text-slate-400">
              پرزه‌ها از «گدام مونتاژ» کم می‌شود. موجودی فعلی هر پرزه در همان سطر دیده می‌شود.
            </p>
          </div>
          {lines.length === 0 ? (
            <p className="p-5 text-center text-sm text-slate-400">هنوز پرزه‌ای اضافه نشده است.</p>
          ) : (
            <table className="w-full text-sm">
              <thead className="bg-slate-50 text-xs text-slate-500">
                <tr>
                  <th className="px-3 py-2 text-start font-medium">پرزه</th>
                  <th className="px-3 py-2 text-start font-medium">موجودی</th>
                  <th className="px-3 py-2 text-start font-medium">مصرف‌شده</th>
                  <th className="w-10" />
                </tr>
              </thead>
              <tbody>
                {lines.map((l) => (
                  <tr key={l.id} className="border-t border-slate-100">
                    <td className="px-3 py-2">
                      <div className="font-medium">{l.name_fa}</div>
                      <div className="ltr text-xs text-slate-400">{l.sku ?? ""}</div>
                    </td>
                    <td className="num px-3 py-2 text-slate-500">
                      {faDigits(l.on_hand ?? 0)} {UNITS[l.unit ?? "piece"] ?? ""}
                    </td>
                    <td className="px-3 py-2">
                      <NumberInput value={l.qty} onChange={(v) => patch(l.id, v ?? 1)} min={1} className="w-28" />
                    </td>
                    <td className="px-3 py-2">
                      <button
                        type="button"
                        className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                        onClick={() => drop(l.id)}
                        aria-label="حذف سطر"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>

        {/* The one figure the whole report is for. */}
        <div className="rounded-xl bg-brand-50 p-4">
          <div className="grid gap-4 md:grid-cols-3">
            <Field label="تاریخ" required>
              <DateInput value={date} onChange={setDate} />
            </Field>
            <Field
              label="تعداد موترسایکل ساخته‌شده"
              required
              hint="مجموع موترسایکل‌هایی که امروز تکمیل شد"
              error={fieldError("motorcycles_built")}
            >
              <NumberInput value={built} onChange={setBuilt} min={0} />
            </Field>
            <Field label="مدل" hint="برای اینکه موترسایکل‌های ساخته‌شده به موجودی انبار اضافه شود" error={fieldError("motorcycle_part_id")}>
              <Select value={model} onChange={(e) => setModel(e.target.value)}>
                <option value="">— فقط شمارش، بدون ثبت در موجودی —</option>
                {(models.data?.rows ?? []).map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name_fa}
                  </option>
                ))}
              </Select>
            </Field>
          </div>
        </div>

        <Field label="یادداشت">
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>

        <p className="rounded-lg bg-slate-50 p-3 text-xs leading-6 text-slate-600">
          برای هر روز فقط یک گزارش ثبت می‌شود. اگر بعداً اشتباهی پیدا شد، یک «تصحیح موجودی» با دلیل ثبت کنید؛ گزارش
          ثبت‌شده پاک نمی‌شود.
        </p>

        <div className="flex gap-2">
          <Button
            type="submit"
            variant="primary"
            loading={busy}
            disabled={lines.length === 0 || built == null}
            icon={<Save className="size-4" />}
          >
            ثبت گزارش
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}
