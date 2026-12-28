import { useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { ArrowRight, BatteryCharging, Bike, Check, Plus, RotateCcw, Trash2, User, Wrench } from "lucide-react";
import {
  Badge, Button, Card, ErrorBox, Field, InfoRow, Input, PageHeader, Select, Spinner, StatusBadge, Textarea,
} from "../components/ui";
import { ConfirmDialog, Modal } from "../components/Modal";
import { MoneyInput } from "../components/inputs";
import { useToast } from "../components/Toast";
import { ApiError, rpc } from "../lib/api";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { CHEMISTRY, REPAIR_KIND, REPAIR_STATUS } from "../lib/labels";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import type { RepairJob } from "./RepairsPage";

interface Problem {
  id: string;
  title: string;
  detail: string | null;
  is_fixed: boolean;
  fixed_date: string | null;
  fixed_note: string | null;
}

export default function RepairDetailPage() {
  const { id = "" } = useParams();
  const nav = useNavigate();
  const toast = useToast();
  const { can } = useAuth();
  const { data, loading, error, reload, setData } = useRpc<{ job: RepairJob; problems: Problem[]; customer: any }>(
    "repairs.get",
    { id },
  );
  const [addOpen, setAddOpen] = useState(false);
  const [closeOpen, setCloseOpen] = useState(false);
  const [removing, setRemoving] = useState<string | null>(null);

  if (loading && !data) return <Spinner />;
  if (!data) return <ErrorBox message={error} />;
  const job = data.job;
  const problems = data.problems ?? [];
  const isBattery = job.kind === "battery";
  const done = job.status === "delivered";
  const allFixed = problems.length > 0 && problems.every((p) => p.is_fixed);

  const call = async (method: string, params: Record<string, unknown>, ok?: string) => {
    try {
      setData(await rpc(method, params));
      if (ok) toast.success(ok);
    } catch (e: any) {
      toast.error(e?.message ?? "عملیات ناموفق بود");
    }
  };

  return (
    <div className="space-y-5">
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            {isBattery ? <BatteryCharging className="size-5 text-brand-600" /> : <Bike className="size-5 text-brand-600" />}
            پذیرش <span className="ltr">{job.job_no}</span>
          </span>
        }
        subtitle={
          <span className="flex flex-wrap items-center gap-3">
            <StatusBadge map={REPAIR_STATUS} value={job.status} />
            <span>{REPAIR_KIND[job.kind]}</span>
            <span>تاریخ پذیرش: {formatDate(job.received_date)}</span>
            {job.fixed_date && <span>ترمیم: {formatDate(job.fixed_date)}</span>}
          </span>
        }
        actions={
          <>
            <Button icon={<ArrowRight className="size-4" />} onClick={() => nav(isBattery ? "/repairs/battery" : "/repairs/motorcycle")}>
              بازگشت
            </Button>
            {!done && can("repairs.fix") && job.status === "received" && (
              <Button icon={<Wrench className="size-4" />} onClick={() => call("repairs.set_status", { id, status: "in_progress" }, "کار شروع شد")}>
                شروع کار
              </Button>
            )}
            {!done && can("repairs.fix") && job.status !== "fixed" && (
              <Button variant="primary" icon={<Check className="size-4" />} onClick={() => setCloseOpen(true)}>
                ثبت ترمیم
              </Button>
            )}
            {!done && job.status === "fixed" && can("repairs.edit") && (
              <Button variant="primary" onClick={() => call("repairs.set_status", { id, status: "delivered" }, "تحویل ثبت شد")}>
                تحویل به مشتری
              </Button>
            )}
          </>
        }
      />

      {job.status === "fixed" && (
        <div className="rounded-xl bg-emerald-50 px-4 py-3 text-sm text-emerald-800 ring-1 ring-emerald-200">
          این {REPAIR_KIND[job.kind]} ترمیم شده و آماده تحویل به مشتری است.
        </div>
      )}
      {job.status === "not_fixable" && (
        <div role="alert" className="rounded-xl bg-red-50 px-4 py-3 text-sm text-red-800 ring-1 ring-red-200">
          این {REPAIR_KIND[job.kind]} قابل ترمیم نیست. {job.work_done}
        </div>
      )}

      <div className="grid gap-5 xl:grid-cols-[1fr_360px]">
        <Card
          title={
            <span className="flex items-center gap-2">
              <Wrench className="size-4.5 text-brand-600" /> مشکلات ثبت‌شده
              <Badge tone={allFixed ? "green" : "amber"}>
                {faDigits(problems.filter((p) => p.is_fixed).length)} از {faDigits(problems.length)}
              </Badge>
            </span>
          }
          actions={
            !done && can("repairs.edit") ? (
              <Button size="sm" icon={<Plus className="size-4" />} onClick={() => setAddOpen(true)}>
                افزودن مشکل
              </Button>
            ) : null
          }
        >
          {problems.length === 0 ? (
            <p className="py-6 text-center text-sm text-slate-400">مشکلی ثبت نشده است.</p>
          ) : (
            <ul className="divide-y divide-slate-100">
              {problems.map((p, i) => (
                <li key={p.id} className="flex items-start gap-3 py-3">
                  <span className="mt-0.5 text-xs font-semibold text-slate-400">{faDigits(i + 1)}</span>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className={p.is_fixed ? "font-medium text-slate-400 line-through" : "font-medium"}>{p.title}</span>
                      {p.is_fixed && <Badge tone="green">ترمیم شد</Badge>}
                      {p.fixed_date && <span className="text-xs text-slate-500">{formatDate(p.fixed_date)}</span>}
                    </div>
                    {p.detail && <p className="mt-0.5 whitespace-pre-line text-sm text-slate-600">{p.detail}</p>}
                    {p.fixed_note && (
                      <p className="mt-1 rounded bg-emerald-50 px-2 py-1 text-xs text-emerald-800">{p.fixed_note}</p>
                    )}
                  </div>
                  {!done && (
                    <div className="flex shrink-0 items-center gap-1">
                      {can("repairs.fix") &&
                        (p.is_fixed ? (
                          <Button
                            size="sm"
                            variant="ghost"
                            icon={<RotateCcw className="size-4" />}
                            onClick={() => call("repairs.set_problem_fixed", { id: p.id, is_fixed: false }, "دوباره باز شد")}
                          >
                            باز کردن
                          </Button>
                        ) : (
                          <FixButton problemId={p.id} onDone={(d) => setData(d)} />
                        ))}
                      {can("repairs.edit") && (
                        <button
                          onClick={() => setRemoving(p.id)}
                          title="حذف مشکل"
                          className="rounded p-1 text-slate-400 hover:text-red-600"
                        >
                          <Trash2 className="size-4" />
                        </button>
                      )}
                    </div>
                  )}
                </li>
              ))}
            </ul>
          )}
        </Card>

        <div className="space-y-5">
          <Card title={<span className="flex items-center gap-2"><User className="size-4.5 text-brand-600" /> مشتری</span>}>
            <InfoRow label="نام">{job.display_name ?? "—"}</InfoRow>
            <InfoRow label="تماس">
              <span className="ltr">{job.customer_on_file_phone ?? job.customer_phone ?? "—"}</span>
            </InfoRow>
            {job.customer_id ? (
              <Button size="sm" variant="ghost" className="mt-2" onClick={() => nav(`/customers/${job.customer_id}`)}>
                پروفایل مشتری
              </Button>
            ) : (
              <p className="mt-2 text-xs text-slate-500">این مشتری در سیستم ثبت نیست؛ نام او دستی وارد شده.</p>
            )}
          </Card>

          <Card
            title={
              <span className="flex items-center gap-2">
                {isBattery ? <BatteryCharging className="size-4.5 text-brand-600" /> : <Bike className="size-4.5 text-brand-600" />}
                مشخصات {REPAIR_KIND[job.kind]}
              </span>
            }
          >
            <InfoRow label="شماره شاسی">
              <span className="ltr">{job.mc_chassis_no}</span>
            </InfoRow>
            {isBattery ? (
              <>
                <InfoRow label="نوع و مدل">{[job.bat_brand, job.bat_model].filter(Boolean).join(" ") || "—"}</InfoRow>
                <InfoRow label="شماره سریال">
                  <span className="ltr">{job.bat_serial ?? "—"}</span>
                </InfoRow>
                <InfoRow label="ترکیب">{job.bat_chemistry ? CHEMISTRY[job.bat_chemistry] : "—"}</InfoRow>
                <InfoRow label="مشخصات">
                  {[job.bat_voltage && `${faDigits(job.bat_voltage)}V`, job.bat_capacity_ah && `${faDigits(job.bat_capacity_ah)}Ah`]
                    .filter(Boolean)
                    .join(" ") || "—"}
                </InfoRow>
                <InfoRow label="تعداد">{faDigits(job.bat_count ?? 1)}</InfoRow>
              </>
            ) : (
              <>
                <InfoRow label="نوع و مدل">{[job.mc_brand, job.mc_model].filter(Boolean).join(" ") || "—"}</InfoRow>
                <InfoRow label="رنگ">{job.mc_color ?? "—"}</InfoRow>
                <InfoRow label="شماره موتور">
                  <span className="ltr">{job.mc_motor_no ?? "—"}</span>
                </InfoRow>
              </>
            )}
            {job.notes && <p className="mt-3 whitespace-pre-line rounded-lg bg-slate-50 p-3 text-sm text-slate-600">{job.notes}</p>}
          </Card>

          {(job.work_done || job.charge || job.technician) && (
            <Card title="کار انجام‌شده">
              <InfoRow label="تخنیکار">{job.technician ?? "—"}</InfoRow>
              <InfoRow label="هزینه">{job.charge ? formatMoney(job.charge) : "—"}</InfoRow>
              {job.work_done && <p className="mt-2 whitespace-pre-line text-sm text-slate-700">{job.work_done}</p>}
            </Card>
          )}
        </div>
      </div>

      <AddProblemModal
        open={addOpen}
        jobId={id}
        onClose={() => setAddOpen(false)}
        onSaved={(d) => {
          setAddOpen(false);
          setData(d);
        }}
      />
      <CloseJobModal
        open={closeOpen}
        jobId={id}
        unfixed={problems.filter((p) => !p.is_fixed).length}
        onClose={() => setCloseOpen(false)}
        onSaved={(d) => {
          setCloseOpen(false);
          setData(d);
        }}
      />
      <ConfirmDialog
        open={!!removing}
        title="حذف مشکل"
        message="این مشکل از فهرست حذف می‌شود."
        confirmLabel="حذف"
        danger
        onClose={() => setRemoving(null)}
        onConfirm={async () => {
          await call("repairs.delete_problem", { id: removing });
          setRemoving(null);
          reload();
        }}
      />
    </div>
  );
}

/** Tick one complaint off, with an optional note about what was done. */
function FixButton({ problemId, onDone }: { problemId: string; onDone: (d: any) => void }) {
  const toast = useToast();
  const [open, setOpen] = useState(false);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);

  const save = async () => {
    setBusy(true);
    try {
      onDone(await rpc("repairs.set_problem_fixed", { id: problemId, is_fixed: true, fixed_note: note }));
      toast.success("مشکل ترمیم شد");
      setOpen(false);
      setNote("");
    } catch (e: any) {
      toast.error(e?.message ?? "ثبت ناموفق بود");
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Button size="sm" icon={<Check className="size-4" />} onClick={() => setOpen(true)}>
        ترمیم شد
      </Button>
      <Modal
        open={open}
        onClose={() => setOpen(false)}
        title="ثبت ترمیم مشکل"
        size="sm"
        footer={
          <>
            <Button variant="primary" loading={busy} onClick={save}>
              ثبت
            </Button>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              لغو
            </Button>
          </>
        }
      >
        <Field label="یادداشت ترمیم" hint="اختیاری — چه کاری انجام شد">
          <Textarea value={note} onChange={(e) => setNote(e.target.value)} />
        </Field>
      </Modal>
    </>
  );
}

function AddProblemModal({
  open,
  jobId,
  onClose,
  onSaved,
}: {
  open: boolean;
  jobId: string;
  onClose: () => void;
  onSaved: (d: any) => void;
}) {
  const toast = useToast();
  const [title, setTitle] = useState("");
  const [detail, setDetail] = useState("");
  const [busy, setBusy] = useState(false);

  const save = async () => {
    if (!title.trim()) return toast.error("شرح مشکل الزامی است");
    setBusy(true);
    try {
      onSaved(await rpc("repairs.add_problem", { job_id: jobId, title, detail }));
      setTitle("");
      setDetail("");
      toast.success("مشکل اضافه شد");
    } catch (e: any) {
      toast.error(e?.message ?? "ثبت ناموفق بود");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="افزودن مشکل"
      footer={
        <>
          <Button variant="primary" loading={busy} onClick={save}>
            افزودن
          </Button>
          <Button variant="ghost" onClick={onClose}>
            لغو
          </Button>
        </>
      }
    >
      <div className="grid gap-4">
        <Field label="شرح مشکل" required>
          <Input value={title} placeholder="مثلاً: شارژ نمی‌شود" onChange={(e) => setTitle(e.target.value)} />
        </Field>
        <Field label="توضیح بیشتر">
          <Textarea value={detail} onChange={(e) => setDetail(e.target.value)} />
        </Field>
      </div>
    </Modal>
  );
}

/** Close the job: what was done, by whom, and what it cost. */
function CloseJobModal({
  open,
  jobId,
  unfixed,
  onClose,
  onSaved,
}: {
  open: boolean;
  jobId: string;
  unfixed: number;
  onClose: () => void;
  onSaved: (d: any) => void;
}) {
  const toast = useToast();
  const [status, setStatus] = useState("fixed");
  const [workDone, setWorkDone] = useState("");
  const [technician, setTechnician] = useState("");
  const [charge, setCharge] = useState<number | null>(0);
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    setErr(null);
    setBusy(true);
    try {
      onSaved(
        await rpc("repairs.set_status", {
          id: jobId,
          status,
          work_done: workDone,
          technician,
          charge: charge ?? 0,
        }),
      );
      toast.success(status === "fixed" ? "ترمیم ثبت شد" : "وضعیت ثبت شد");
    } catch (e: any) {
      setErr(e);
      toast.error(e?.message ?? "ثبت ناموفق بود");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="ثبت نتیجه کار"
      footer={
        <>
          <Button variant="primary" loading={busy} onClick={save}>
            ثبت
          </Button>
          <Button variant="ghost" onClick={onClose}>
            لغو
          </Button>
        </>
      }
    >
      <ErrorBox message={err?.message} />
      {unfixed > 0 && status === "fixed" && (
        <div className="mb-4 rounded-lg bg-amber-50 px-4 py-3 text-sm text-amber-800 ring-1 ring-amber-200">
          هنوز {faDigits(unfixed)} مشکل ترمیم‌نشده در فهرست است. اگر کار تمام شده، آن‌ها را هم ترمیم‌شده علامت بزنید.
        </div>
      )}
      <div className="grid gap-4 md:grid-cols-2">
        <Field label="نتیجه">
          <Select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="fixed">ترمیم شد</option>
            <option value="not_fixable">قابل ترمیم نیست</option>
            <option value="in_progress">هنوز در جریان است</option>
          </Select>
        </Field>
        <Field label="تخنیکار">
          <Input value={technician} onChange={(e) => setTechnician(e.target.value)} />
        </Field>
        <Field label="هزینه">
          <MoneyInput value={charge} onChange={setCharge} />
        </Field>
        <Field label="کار انجام شده" className="md:col-span-2">
          <Textarea value={workDone} placeholder="چه کاری انجام شد" onChange={(e) => setWorkDone(e.target.value)} />
        </Field>
      </div>
    </Modal>
  );
}
