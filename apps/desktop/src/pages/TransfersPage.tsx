import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowRight, Check, Send, Trash2, Truck, X } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatDateTime, formatNumber, todayIso } from "../lib/format";
import { REQUEST_STATUS, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { ConfirmDialog, Modal } from "../components/Modal";
import { DateInput, NumberInput, PartPicker, WorkerInput, type PartOption } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, EmptyState, ErrorBox, Field, InfoRow, PageHeader, Select, Spinner, StatusBadge, Textarea } from "../components/ui";

/**
 * Sending goods to the shop.
 *
 * The manager asks; the owner decides; the manager then moves the goods. The
 * point is that the person sending them is not the person who agreed to it, so
 * nothing here lets one account do both halves.
 */
export default function TransfersPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [status, setStatus] = useState("");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const [asking, setAsking] = useState(false);

  const { data, loading, error, reload } = useRpc<{ rows: any[]; total: number; pending: number }>("transfers.list", {
    status: status || null,
    from: range.from,
    to: range.to,
    limit: 300,
  });

  return (
    <div>
      <PageHeader
        title="ارسال به فروشگاه"
        subtitle={data ? `${formatNumber(data.total)} درخواست` : undefined}
        actions={
          can("stock.move") && (
            <Button variant="primary" icon={<Send className="size-4" />} onClick={() => setAsking(true)}>
              درخواست جدید
            </Button>
          )
        }
      />

      {/* Whoever can approve should see immediately that something waits. */}
      {can("stock.approve") && (data?.pending ?? 0) > 0 && (
        <Card className="mb-4 border-amber-200 bg-amber-50">
          <div className="flex items-center gap-3 text-sm text-amber-900">
            <Truck className="size-5 shrink-0" />
            <span className="flex-1">
              {faDigits(data!.pending)} درخواست در انتظار تأیید شماست.
            </span>
            <Button size="sm" onClick={() => setStatus("pending")}>
              نمایش
            </Button>
          </div>
        </Card>
      )}

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-56">
          <option value="">همه وضعیت‌ها</option>
          {Object.entries(REQUEST_STATUS).map(([k, v]) => (
            <option key={k} value={k}>
              {v.label}
            </option>
          ))}
        </Select>
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(pr, r) => {
            setPreset(pr);
            setRange(r);
          }}
        />
      </div>

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/transfers/${r.id}`)}
        empty="درخواستی در این بازه نیست"
        columns={[
          { key: "doc_no", header: "شماره", render: (r) => <span className="ltr text-xs font-medium">{r.doc_no}</span> },
          { key: "request_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.request_date) },
          { key: "worker_name", header: "کارگر", render: (r) => <span className="font-medium">{r.worker_name ?? "—"}</span> },
          { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={REQUEST_STATUS} value={r.status} /> },
          { key: "part_count", header: "اقلام", align: "end", render: (r) => faDigits(r.part_count) },
          { key: "total_qty", header: "تعداد", align: "end", sortable: true, render: (r) => faDigits(r.total_qty) },
          {
            key: "decided_by_name",
            header: "تصمیم",
            render: (r) =>
              r.decided_at ? (
                <span className="text-xs text-slate-500">
                  {r.decided_by_name ?? "—"} · {formatDate(r.decided_at.slice(0, 10))}
                </span>
              ) : (
                "—"
              ),
          },
        ]}
      />

      {!loading && data?.rows.length === 0 && (
        <EmptyState icon={<Truck className="size-8" />} title="هنوز درخواستی ثبت نشده">
          برای فرستادن جنس به فروشگاه، اول درخواست ثبت کنید. پس از تأیید مالک، خودتان آن را ارسال می‌کنید.
        </EmptyState>
      )}

      <RequestForm
        open={asking}
        onClose={() => setAsking(false)}
        onSaved={(r) => {
          setAsking(false);
          reload();
          toast.success(`درخواست ${r.doc_no} ثبت شد و برای تأیید فرستاده شد`);
          navigate(`/transfers/${r.id}`);
        }}
      />
    </div>
  );
}

interface Line extends PartOption {
  qty: number;
}

function RequestForm({
  open,
  onClose,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  onSaved: (r: { id: string; doc_no: string }) => void;
}) {
  const [date, setDate] = useState<string | null>(todayIso());
  const [worker, setWorker] = useState("");
  const [note, setNote] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setDate(todayIso());
    setWorker("");
    setNote("");
    setLines([]);
    setErr(null);
  }, [open]);

  const add = (p: PartOption) => setLines((ls) => (ls.some((l) => l.id === p.id) ? ls : [...ls, { ...p, qty: 1 }]));
  const patch = (id: string, qty: number) => setLines((ls) => ls.map((l) => (l.id === id ? { ...l, qty } : l)));
  const drop = (id: string) => setLines((ls) => ls.filter((l) => l.id !== id));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      onSaved(
        await rpc<{ id: string; doc_no: string }>("transfers.create", {
          request_date: date,
          worker_name: worker.trim(),
          note: note.trim() || null,
          lines: lines.map((l) => ({ part_id: l.id, qty: l.qty })),
        }),
      );
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} size="xl" title="درخواست ارسال به فروشگاه">
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <div className="grid gap-4 md:grid-cols-3">
          <Field label="تاریخ" required>
            <DateInput value={date} onChange={setDate} />
          </Field>
          <Field
            label="نام کارگر"
            required
            hint="کسی که جنس را به فروشگاه می‌برد"
            error={err?.field === "worker_name" ? err.message : null}
            className="md:col-span-2"
          >
            <WorkerInput value={worker} onChange={setWorker} invalid={err?.field === "worker_name"} autoFocus />
          </Field>
        </div>

        <div className="rounded-xl border border-slate-200">
          <div className="border-b border-slate-100 p-3">
            <PartPicker onPick={add} placeholder="پرزه یا موترسایکل را اضافه کنید یا بارکد بخوانید..." />
          </div>
          {lines.length === 0 ? (
            <p className="p-5 text-center text-sm text-slate-400">هنوز چیزی اضافه نشده است.</p>
          ) : (
            <table className="w-full text-sm">
              <thead className="bg-slate-50 text-xs text-slate-500">
                <tr>
                  <th className="px-3 py-2 text-start font-medium">قلم</th>
                  <th className="px-3 py-2 text-start font-medium">موجودی</th>
                  <th className="px-3 py-2 text-start font-medium">تعداد درخواستی</th>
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

        <Field label="یادداشت">
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>
        <p className="rounded-lg bg-slate-50 p-3 text-xs leading-6 text-slate-600">
          با ثبت این درخواست هیچ جنسی جابه‌جا نمی‌شود. پس از تأیید مالک، از همین صفحه آن را ارسال می‌کنید.
        </p>

        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={!worker.trim() || lines.length === 0}>
            ثبت درخواست
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}

/** One request: what was asked for, who decided, and the button to move it. */
export function TransferDetailPage() {
  const { id = "" } = useParams();
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [rejecting, setRejecting] = useState(false);
  const [approving, setApproving] = useState(false);
  const [posting, setPosting] = useState(false);
  const { data, loading, error, reload } = useRpc<{ request: any; lines: any[] }>("transfers.get", { id });

  if (loading && !data) return <Spinner />;
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const r = data.request;
  const lines = data.lines;
  // What is on the shelf *now*, so the owner decides against the truth.
  const short = lines.filter((l) => l.qty > l.available);

  const act = async (method: string, params: Record<string, unknown>, ok: string) => {
    try {
      const res = await rpc<any>(method, params);
      toast.success(ok);
      reload();
      if (method === "transfers.post" && res?.doc?.id) navigate(`/movements/${res.doc.id}`);
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <StatusBadge map={REQUEST_STATUS} value={r.status} />
            <span className="ltr">{r.doc_no}</span>
          </span>
        }
        subtitle={
          <Link to="/transfers" className="flex items-center gap-1 text-brand-700 hover:underline">
            <ArrowRight className="size-3.5" />
            درخواست‌های ارسال
          </Link>
        }
        actions={
          <>
            {r.status === "pending" && can("stock.approve") && (
              <>
                <Button variant="primary" icon={<Check className="size-4" />} onClick={() => setApproving(true)}>
                  تأیید
                </Button>
                <Button variant="danger" icon={<X className="size-4" />} onClick={() => setRejecting(true)}>
                  رد
                </Button>
              </>
            )}
            {r.status === "approved" && can("stock.move") && (
              <Button variant="primary" icon={<Truck className="size-4" />} onClick={() => setPosting(true)}>
                ارسال کن
              </Button>
            )}
          </>
        }
      />

      <div className="grid gap-4 lg:grid-cols-3">
        <Card title="مشخصات درخواست">
          <InfoRow label="تاریخ">{formatDate(r.request_date)}</InfoRow>
          <InfoRow label="کارگر">{r.worker_name ?? "—"}</InfoRow>
          <InfoRow label="از">{r.from_name ?? "—"}</InfoRow>
          <InfoRow label="به">{r.to_name ?? "—"}</InfoRow>
          {r.decided_at && (
            <>
              <InfoRow label="تصمیم توسط">{r.decided_by_name ?? "—"}</InfoRow>
              <InfoRow label="تاریخ تصمیم">{formatDateTime(r.decided_at)}</InfoRow>
            </>
          )}
          {r.decision_note && (
            <p className="mt-3 rounded-lg bg-slate-50 p-3 text-sm leading-7 text-slate-700">{r.decision_note}</p>
          )}
          {r.note && <p className="mt-3 whitespace-pre-line text-sm leading-7 text-slate-600">{r.note}</p>}
          {r.posted_doc_id && (
            <InfoRow label="سند ارسال">
              <Link to={`/movements/${r.posted_doc_id}`} className="text-brand-700 hover:underline">
                مشاهده
              </Link>
            </InfoRow>
          )}
          {r.status === "pending" && can("stock.move") && (
            <Button
              className="mt-3"
              size="sm"
              onClick={() => act("transfers.cancel", { id }, "درخواست لغو شد")}
            >
              لغو درخواست
            </Button>
          )}
        </Card>

        <Card title="اقلام" className="lg:col-span-2" padded={false}>
          {short.length > 0 && r.status !== "posted" && (
            <div className="border-b border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-900">
              موجودی فعلی برای {faDigits(short.length)} قلم کمتر از تعداد درخواستی است. ارسال تا وقتی موجودی کافی نشود
              انجام نمی‌شود.
            </div>
          )}
          <table className="w-full text-sm">
            <thead className="bg-slate-50 text-xs text-slate-500">
              <tr>
                <th className="px-4 py-2 text-start font-medium">قلم</th>
                <th className="px-4 py-2 text-start font-medium">محل</th>
                <th className="px-4 py-2 text-end font-medium">درخواستی</th>
                <th className="px-4 py-2 text-end font-medium">موجودی فعلی</th>
              </tr>
            </thead>
            <tbody>
              {lines.map((l) => (
                <tr key={l.id} className="border-t border-slate-100">
                  <td className="px-4 py-2">
                    <Link to={`/parts/${l.part_id}`} className="font-medium text-brand-700 hover:underline">
                      {l.part_name}
                    </Link>
                    <div className="ltr text-xs text-slate-400">{l.sku ?? ""}</div>
                  </td>
                  <td className="ltr px-4 py-2 text-xs">{l.storage_location ?? "—"}</td>
                  <td className="num px-4 py-2 text-end font-semibold">
                    {faDigits(l.qty)} <span className="text-xs font-normal text-slate-400">{UNITS[l.unit] ?? ""}</span>
                  </td>
                  <td
                    className={
                      l.qty > l.available ? "num px-4 py-2 text-end font-semibold text-red-700" : "num px-4 py-2 text-end text-slate-500"
                    }
                  >
                    {faDigits(l.available)}
                    {l.qty > l.available && <Badge tone="red">کم</Badge>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </Card>
      </div>

      <ConfirmDialog
        open={approving}
        title="تأیید ارسال"
        message="با تأیید، انباردار اجازه پیدا می‌کند این اقلام را به فروشگاه بفرستد. جنس در همین لحظه جابه‌جا نمی‌شود."
        confirmLabel="تأیید"
        onClose={() => setApproving(false)}
        onConfirm={(reason) => act("transfers.approve", { id, note: reason || null }, "درخواست تأیید شد")}
      />
      <ConfirmDialog
        open={rejecting}
        title="رد درخواست"
        message="دلیل رد را بنویسید. این متن برای انباردار نشان داده می‌شود."
        confirmLabel="رد درخواست"
        danger
        requireReason
        onClose={() => setRejecting(false)}
        onConfirm={(reason) => act("transfers.reject", { id, note: reason }, "درخواست رد شد")}
      />
      <ConfirmDialog
        open={posting}
        title="ارسال به فروشگاه"
        message="اقلام تأییدشده از انبار کم و به فروشگاه اضافه می‌شود و یک سند ارسال ساخته می‌شود."
        confirmLabel="ارسال کن"
        onClose={() => setPosting(false)}
        onConfirm={() => act("transfers.post", { id }, "اقلام به فروشگاه ارسال شد")}
      />
    </div>
  );
}
