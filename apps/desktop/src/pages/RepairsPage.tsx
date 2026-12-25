import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { BatteryCharging, Bike, Plus, Wrench, X } from "lucide-react";
import { Badge, Button, Card, ErrorBox, Field, Input, PageHeader, Select, StatusBadge, Textarea } from "../components/ui";
import { DataTable, type Column } from "../components/DataTable";
import { SearchInput, CustomerPicker, CardInput, NumberInput, type CustomerOption } from "../components/inputs";
import { Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { ApiError, rpc } from "../lib/api";
import { useRpc, useDebounced } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { CHEMISTRY, REPAIR_STATUS, SYNC_STATE } from "../lib/labels";
import { faDigits, formatDate, formatMoney } from "../lib/format";

export type RepairKind = "battery" | "motorcycle";

export interface RepairJob {
  id: string;
  job_no: string;
  kind: RepairKind;
  customer_id: string | null;
  customer_name: string | null;
  customer_phone: string | null;
  customer_on_file: string | null;
  customer_on_file_phone: string | null;
  display_name: string | null;
  mc_chassis_no: string;
  mc_brand: string | null;
  mc_model: string | null;
  mc_color: string | null;
  mc_motor_no: string | null;
  bat_brand: string | null;
  bat_model: string | null;
  bat_serial: string | null;
  bat_chemistry: string | null;
  bat_voltage: number | null;
  bat_capacity_ah: number | null;
  bat_count: number | null;
  received_date: string;
  status: string;
  work_done: string | null;
  charge: number | null;
  technician: string | null;
  fixed_date: string | null;
  delivered_date: string | null;
  notes: string | null;
  sync_state: string;
  problem_count: number;
  problem_fixed: number;
}

/** What the page is called and which icon it carries, per bench. */
export const KIND_UI: Record<RepairKind, { title: string; item: string; icon: React.ReactNode }> = {
  battery: { title: "تعمیر باتری", item: "باتری", icon: <BatteryCharging className="size-4.5 text-brand-600" /> },
  motorcycle: { title: "تعمیر موترسایکل", item: "موترسایکل", icon: <Bike className="size-4.5 text-brand-600" /> },
};

export default function RepairsPage({ kind }: { kind: RepairKind }) {
  const nav = useNavigate();
  const { can } = useAuth();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("open");
  const [open, setOpen] = useState(false);
  const dq = useDebounced(q);
  const ui = KIND_UI[kind];

  const { data, loading, error, reload } = useRpc<{ rows: RepairJob[]; total: number; open: number }>("repairs.list", {
    kind,
    q: dq,
    status,
    limit: 1000,
  });
  const rows = data?.rows ?? [];

  const columns: Column<RepairJob>[] = [
    { key: "job_no", header: "شماره پذیرش", className: "ltr text-left font-medium", sortable: true },
    {
      key: "received_date",
      header: "تاریخ پذیرش",
      sortable: true,
      sortValue: (r) => r.received_date,
      render: (r) => formatDate(r.received_date),
    },
    {
      key: "display_name",
      header: "مشتری",
      sortable: true,
      render: (r) => (
        <div>
          <div className="font-medium">{r.display_name ?? "—"}</div>
          <div className="text-xs text-slate-500 ltr">{r.customer_on_file_phone ?? r.customer_phone ?? ""}</div>
        </div>
      ),
    },
    { key: "mc_chassis_no", header: "شماره شاسی", className: "ltr text-left", sortable: true },
    kind === "battery"
      ? {
          key: "bat_serial",
          header: "باتری",
          render: (r) => (
            <div>
              <div>{r.bat_brand ?? "—"}</div>
              {r.bat_serial && <div className="text-xs text-slate-500 ltr">{r.bat_serial}</div>}
            </div>
          ),
        }
      : {
          key: "mc_brand",
          header: "موترسایکل",
          render: (r) => (
            <div>
              <div>
                {r.mc_brand} {r.mc_model}
              </div>
              {r.mc_motor_no && <div className="text-xs text-slate-500 ltr">{r.mc_motor_no}</div>}
            </div>
          ),
        },
    {
      key: "problems",
      header: "مشکلات",
      render: (r) => (
        <span className="flex items-center gap-1.5 text-xs">
          <Wrench className={r.problem_fixed >= r.problem_count && r.problem_count > 0 ? "size-3.5 text-emerald-600" : "size-3.5 text-slate-400"} />
          <span className="font-medium">
            {faDigits(r.problem_fixed)} از {faDigits(r.problem_count)}
          </span>
          <span className="text-slate-500">ترمیم شده</span>
        </span>
      ),
    },
    { key: "charge", header: "هزینه", align: "end", render: (r) => (r.charge ? formatMoney(r.charge) : "—") },
    { key: "status", header: "وضعیت", render: (r) => <StatusBadge map={REPAIR_STATUS} value={r.status} /> },
    { key: "sync_state", header: "همگام", render: (r) => <StatusBadge map={SYNC_STATE} value={r.sync_state} /> },
  ];

  return (
    <div className="space-y-5">
      <PageHeader
        title={ui.title}
        subtitle={
          data ? (
            <>
              {faDigits(data.total)} پذیرش — {faDigits(data.open)} مورد باز
            </>
          ) : null
        }
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="مشتری، تماس، شاسی، سریال باتری، شماره پذیرش..." />
            <Select value={status} onChange={(e) => setStatus(e.target.value)} className="w-44">
              <option value="open">باز (در جریان)</option>
              <option value="">همه</option>
              {Object.entries(REPAIR_STATUS).map(([v, l]) => (
                <option key={v} value={v}>
                  {l.label}
                </option>
              ))}
            </Select>
            {can("repairs.edit") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setOpen(true)}>
                پذیرش جدید
              </Button>
            )}
          </>
        }
      />
      <ErrorBox message={error} />

      <Card padded={false}>
        <DataTable
          columns={columns}
          rows={rows}
          loading={loading}
          onRowClick={(r) => nav(`/repairs/${r.id}`)}
          empty={`هیچ ${ui.item} برای تعمیر ثبت نشده`}
        />
      </Card>

      <IntakeModal
        kind={kind}
        open={open}
        onClose={() => setOpen(false)}
        onSaved={(id) => {
          setOpen(false);
          reload();
          nav(`/repairs/${id}`);
        }}
      />
    </div>
  );
}

/** A complaint typed on the intake form, before the job exists. */
interface DraftProblem {
  key: string;
  title: string;
  detail: string;
}

/**
 * Booking a machine in. The customer is either picked off the file or his name
 * is simply written down, because most people who walk in with a dead battery
 * have never bought anything here.
 */
function IntakeModal({
  kind,
  open,
  onClose,
  onSaved,
}: {
  kind: RepairKind;
  open: boolean;
  onClose: () => void;
  onSaved: (id: string) => void;
}) {
  const toast = useToast();
  const ui = KIND_UI[kind];
  const [f, setF] = useState<Record<string, any>>({});
  const [existing, setExisting] = useState<CustomerOption | null>(null);
  const [problems, setProblems] = useState<DraftProblem[]>([]);
  const [err, setErr] = useState<ApiError | null>(null);
  const [saving, setSaving] = useState(false);
  const [card, setCard] = useState("");
  const [found, setFound] = useState<any | null>(null);

  const reset = () => {
    setF({ bat_count: 1 });
    setExisting(null);
    setProblems([]);
    setErr(null);
    setCard("");
    setFound(null);
  };

  /**
   * The card on the machine's handlebars, scanned at the repair counter.
   *
   * Everything the shop already knows about this motorcycle is written on its
   * factor, so none of it is typed again: the owner, the machine and its
   * battery are filled in from there and the clerk writes only what is wrong
   * with it. The factor also says whether the battery is still under warranty,
   * which is the first thing the bench needs to know and the one thing nobody
   * can tell by looking at the machine.
   */
  const scanCard = async (uid: string) => {
    const q = uid.trim();
    if (q.length < 3) return;
    setErr(null);
    try {
      const out = await rpc<{ rows: any[] }>("invoices.lookup", { q });
      const row = out.rows?.[0];
      if (!row) {
        setFound(null);
        toast.error("این کارت به هیچ فاکتوری وصل نیست");
        return;
      }
      setFound(row);
      // The current owner, not the first buyer: a motorcycle that was sold on
      // belongs to whoever has it now, and he is the one at the counter.
      if (row.current_owner_id) {
        setExisting({ id: row.current_owner_id, full_name: row.owner_name ?? "", phone: row.owner_phone ?? null });
      }
      setF((prev) => ({
        ...prev,
        mc_chassis_no: row.mc_chassis_no ?? prev.mc_chassis_no ?? "",
        mc_brand: row.mc_brand ?? "",
        mc_model: row.mc_model ?? "",
        mc_color: row.mc_color ?? "",
        mc_motor_no: row.mc_motor_no ?? "",
        bat_brand: row.bat_brand ?? "",
        bat_model: row.bat_model ?? "",
        bat_serial: row.bat_serial ?? "",
        bat_chemistry: row.bat_chemistry ?? "",
        bat_voltage: row.bat_voltage ?? "",
        bat_capacity_ah: row.bat_capacity_ah ?? "",
        bat_count: row.bat_count ?? prev.bat_count ?? 1,
      }));
      toast.success(`فاکتور ${faDigits(row.invoice_no ?? "")} پیدا شد`);
    } catch (e: any) {
      setFound(null);
      toast.error(e?.message ?? "جستجوی کارت ناموفق بود");
    }
  };

  const set = (k: string, v: any) => setF((s) => ({ ...s, [k]: v }));
  const fe = (k: string) => (err?.field === k ? err.message : null);
  const text = (key: string, label: string, opts: { required?: boolean; ltr?: boolean } = {}) => (
    <Field label={label} required={opts.required} error={fe(key)}>
      <Input
        value={f[key] ?? ""}
        className={opts.ltr ? "ltr text-left uppercase" : undefined}
        onChange={(e) => set(key, e.target.value)}
      />
    </Field>
  );

  const addProblem = () =>
    setProblems((p) => [...p, { key: `${Date.now()}-${p.length}`, title: "", detail: "" }]);
  const setProblem = (key: string, patch: Partial<DraftProblem>) =>
    setProblems((p) => p.map((x) => (x.key === key ? { ...x, ...patch } : x)));

  const save = async () => {
    setErr(null);
    if (!existing && !String(f.customer_name ?? "").trim()) {
      setErr(new ApiError("VALIDATION", "نام مشتری الزامی است", "customer_name"));
      return;
    }
    if (!String(f.mc_chassis_no ?? "").trim()) {
      setErr(new ApiError("VALIDATION", "شماره شاسی الزامی است", "mc_chassis_no"));
      return;
    }
    const named = problems.filter((p) => p.title.trim());
    if (!named.length) {
      setErr(new ApiError("VALIDATION", "حداقل یک مشکل را ثبت کنید", "problems"));
      toast.error("حداقل یک مشکل را ثبت کنید");
      return;
    }

    setSaving(true);
    try {
      const row: Record<string, any> = { ...f, kind };
      if (existing) {
        row.customer_id = existing.id;
        delete row.customer_name;
        delete row.customer_phone;
      }
      for (const k of Object.keys(row)) if (row[k] === "") delete row[k];
      const out = await rpc<any>("repairs.save", {
        row,
        problems: named.map((p) => ({ title: p.title, detail: p.detail || null })),
      });
      toast.success(`پذیرش ${out.job.job_no} ثبت شد`);
      reset();
      onSaved(out.job.id);
    } catch (e: any) {
      setErr(e);
      toast.error(e?.message ?? "ثبت پذیرش ناموفق بود");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={`پذیرش ${ui.title}`}
      size="lg"
      footer={
        <>
          <Button variant="primary" loading={saving} onClick={save}>
            ثبت پذیرش
          </Button>
          <Button variant="ghost" onClick={onClose}>
            لغو
          </Button>
        </>
      }
    >
      <ErrorBox message={err && !err.field ? err.message : null} />

      <div className="grid gap-4 md:grid-cols-3">
        <Field
          label="کارت NFC موترسایکل"
          hint="کارت را روی ریدر بگذارید تا مشخصات مشتری، موترسایکل و باتری خودش پر شود. بعد فقط مشکلات را بنویسید."
          className="md:col-span-3"
        >
          <CardInput value={card} onChange={setCard} onScan={scanCard} autoFocus placeholder="کارت را اسکن کنید" />
        </Field>

        {found && (
          <div className="md:col-span-3 rounded-lg border border-emerald-200 bg-emerald-50 p-3 text-sm">
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
              <span className="font-medium">فاکتور {faDigits(found.invoice_no ?? "")}</span>
              <span className="text-slate-600">
                خریداری شده: {formatDate(found.sale_date)}
              </span>
              <span className="text-slate-600">
                مالک فعلی: {found.owner_name ?? "—"}
                {found.owner_phone ? ` · ${faDigits(found.owner_phone)}` : ""}
              </span>
              {found.is_transferred ? <Badge tone="amber">انتقال‌یافته</Badge> : null}
            </div>
            <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1">
              {/* The first thing the bench asks: does the shop pay for this, or does he? */}
              <span>
                گرانتی باتری:{" "}
                {found.bat_warranty_state === "active" ? (
                  <Badge tone="green">فعال تا {formatDate(found.bat_warranty_end)}</Badge>
                ) : found.bat_warranty_state === "expired" ? (
                  <Badge tone="red">ختم شده ({formatDate(found.bat_warranty_end)})</Badge>
                ) : (
                  <Badge>بدون گرانتی</Badge>
                )}
              </span>
              <span>
                آچارکشی رایگان:{" "}
                {found.free_service_state === "available" ? (
                  <Badge tone="green">
                    {faDigits(String(found.free_remaining ?? 0))} مراجعه باقی · تا {formatDate(found.free_service_end)}
                  </Badge>
                ) : found.free_service_state === "used_up" ? (
                  <Badge tone="amber">مراجعه‌ها تمام شده</Badge>
                ) : found.free_service_state === "expired" ? (
                  <Badge tone="red">مهلت ختم شده</Badge>
                ) : (
                  <Badge>ندارد</Badge>
                )}
              </span>
            </div>
          </div>
        )}

        <Field
          label="مشتری قبلی"
          hint="اگر در سیستم ثبت است، او را جستجو کنید"
          error={fe("customer_id")}
          className="md:col-span-3"
        >
          <CustomerPicker value={existing} onPick={setExisting} onClear={() => setExisting(null)} />
        </Field>

        {!existing && (
          <>
            <Field label="نام مشتری" required error={fe("customer_name")}>
              <Input value={f.customer_name ?? ""} onChange={(e) => set("customer_name", e.target.value)} />
            </Field>
            <Field label="شماره تماس" error={fe("customer_phone")}>
              <Input
                value={f.customer_phone ?? ""}
                className="ltr text-left"
                onChange={(e) => set("customer_phone", e.target.value)}
              />
            </Field>
          </>
        )}

        {text("mc_chassis_no", "شماره شاسی موترسایکل", { required: true, ltr: true })}

        {kind === "motorcycle" ? (
          <>
            {text("mc_brand", "نوع موترسایکل")}
            {text("mc_model", "مدل")}
            {text("mc_color", "رنگ")}
            {text("mc_motor_no", "شماره موتور", { ltr: true })}
          </>
        ) : (
          <>
            {text("bat_brand", "نوع باتری")}
            {text("bat_model", "مدل باتری")}
            {text("bat_serial", "شماره سریال باتری", { ltr: true })}
            <Field label="ترکیب باتری" error={fe("bat_chemistry")}>
              <Select value={f.bat_chemistry ?? ""} onChange={(e) => set("bat_chemistry", e.target.value)}>
                <option value="">— انتخاب نشده —</option>
                {Object.entries(CHEMISTRY).map(([v, l]) => (
                  <option key={v} value={v}>
                    {l}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="ولتاژ (V)" error={fe("bat_voltage")}>
              <NumberInput value={f.bat_voltage} min={0} max={1000} onChange={(v) => set("bat_voltage", v)} />
            </Field>
            <Field label="ظرفیت (Ah)" error={fe("bat_capacity_ah")}>
              <NumberInput value={f.bat_capacity_ah} min={0} max={1000} onChange={(v) => set("bat_capacity_ah", v)} />
            </Field>
            <Field label="تعداد باتری" error={fe("bat_count")}>
              <NumberInput value={f.bat_count} min={1} max={20} onChange={(v) => set("bat_count", v)} />
            </Field>
          </>
        )}
      </div>

      <div className="mt-5 border-t border-slate-100 pt-4">
        <div className="mb-3 flex items-center justify-between">
          <h3 className="flex items-center gap-2 text-sm font-semibold text-slate-700">
            <Wrench className="size-4 text-brand-600" />
            مشکلات {ui.item}
          </h3>
          <Button size="sm" icon={<Plus className="size-4" />} onClick={addProblem}>
            افزودن مشکل
          </Button>
        </div>

        {problems.length === 0 ? (
          <p className="rounded-lg bg-slate-50 px-4 py-3 text-sm text-slate-500">
            مشکلاتی را که مشتری می‌گوید یکی‌یکی اضافه کنید تا بعداً فراموش نشود.
          </p>
        ) : (
          <div className="space-y-3">
            {problems.map((p, i) => (
              <div key={p.key} className="rounded-xl border border-slate-200 p-3">
                <div className="flex items-start gap-2">
                  <span className="mt-2 text-xs font-semibold text-slate-400">{faDigits(i + 1)}</span>
                  <div className="grid flex-1 gap-2">
                    <Input
                      value={p.title}
                      placeholder="شرح مشکل (مثلاً: شارژ نمی‌شود)"
                      onChange={(e) => setProblem(p.key, { title: e.target.value })}
                    />
                    <Textarea
                      value={p.detail}
                      placeholder="توضیح بیشتر (اختیاری)"
                      onChange={(e) => setProblem(p.key, { detail: e.target.value })}
                    />
                  </div>
                  <button
                    type="button"
                    onClick={() => setProblems((all) => all.filter((x) => x.key !== p.key))}
                    className="mt-1.5 rounded p-1 text-slate-400 hover:text-red-600"
                    aria-label="حذف مشکل"
                  >
                    <X className="size-4" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
        {fe("problems") && (
          <p role="alert" className="mt-2 text-sm text-red-600">
            {fe("problems")}
          </p>
        )}
      </div>

      <Field label="یادداشت" error={fe("notes")} className="mt-4">
        <Textarea value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} />
      </Field>

      <p className="mt-3 flex items-center gap-2 text-xs text-slate-500">
        <Badge tone="blue">پذیرش شده</Badge>
        تاریخ پذیرش امروز ثبت می‌شود و تیم تعمیر آن را در فهرست خود می‌بیند.
      </p>
    </Modal>
  );
}
