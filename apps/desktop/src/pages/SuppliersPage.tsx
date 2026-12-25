import { useState } from "react";
import { Pencil, Plus, Trash2, Truck } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog, Modal } from "../components/Modal";
import { SearchInput } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Badge, Button, EmptyState, ErrorBox, Field, Input, PageHeader, Select, Textarea } from "../components/ui";

interface Supplier {
  id?: string;
  name?: string;
  phone?: string | null;
  address?: string | null;
  notes?: string | null;
  active?: boolean;
  purchase_count?: number;
  last_purchase_date?: string | null;
  balance?: number;
}

/** Who the shop buys parts from. Click a row for its account. */
export default function SuppliersPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [q, setQ] = useState("");
  const [editing, setEditing] = useState<Supplier | null | undefined>(undefined);
  const [removing, setRemoving] = useState<Supplier | null>(null);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<Supplier[]>("suppliers.list", { q: dq });

  const remove = async () => {
    if (!removing?.id) return;
    try {
      await rpc("suppliers.delete", { id: removing.id });
      toast.success("تأمین‌کننده حذف شد");
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title="تأمین‌کنندگان"
        subtitle={data ? `${faDigits(data.length)} تأمین‌کننده` : undefined}
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="نام یا شماره تماس..." autoFocus />
            {can("suppliers.edit") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEditing(null)}>
                تأمین‌کننده جدید
              </Button>
            )}
          </>
        }
      />
      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data}
        empty="تأمین‌کننده‌ای پیدا نشد"
        rowClassName={(r) => (r.active === false ? "opacity-50" : "")}
        onRowClick={(r) => r.id && navigate(`/suppliers/${r.id}`)}
        columns={[
          {
            key: "name",
            header: "نام",
            sortable: true,
            render: (r) => (
              <span className="flex items-center gap-2">
                <span className="font-medium">{r.name}</span>
                {r.active === false && <Badge tone="slate">غیرفعال</Badge>}
              </span>
            ),
          },
          { key: "phone", header: "تماس", render: (r) => (r.phone ? <span className="ltr">{r.phone}</span> : "—") },
          { key: "address", header: "آدرس", render: (r) => r.address ?? "—" },
          {
            key: "purchase_count",
            header: "خریدها",
            align: "end",
            sortable: true,
            render: (r) => faDigits(r.purchase_count ?? 0),
          },
          {
            key: "last_purchase_date",
            header: "آخرین خرید",
            sortable: true,
            sortValue: (r) => r.last_purchase_date ?? "",
            render: (r) => (r.last_purchase_date ? formatDate(r.last_purchase_date) : "—"),
          },
          {
            key: "balance",
            header: "قرض",
            align: "end",
            render: (r) =>
              r.balance ? (
                <span className="num font-medium text-amber-700">{formatMoney(r.balance)}</span>
              ) : (
                <span className="text-slate-300">—</span>
              ),
          },
          {
            key: "actions",
            header: "",
            render: (r) =>
              can("suppliers.edit") && (
                <span className="flex gap-1">
                  <button
                    className="rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
                    title="ویرایش"
                    onClick={(e) => {
                      // The row itself opens the account; these must not do
                      // both.
                      e.stopPropagation();
                      setEditing(r);
                    }}
                  >
                    <Pencil className="size-3.5" />
                  </button>
                  <button
                    className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                    title="حذف"
                    onClick={(e) => {
                      e.stopPropagation();
                      setRemoving(r);
                    }}
                  >
                    <Trash2 className="size-3.5" />
                  </button>
                </span>
              ),
          },
        ]}
      />

      {!loading && data?.length === 0 && !q && (
        <EmptyState icon={<Truck className="size-8" />} title="هنوز تأمین‌کننده‌ای ثبت نشده">
          تأمین‌کننده را ثبت کنید تا در رسید جنس و خرید قابل انتخاب باشد.
        </EmptyState>
      )}

      <SupplierModal
        open={editing !== undefined}
        supplier={editing}
        onClose={() => setEditing(undefined)}
        onSaved={() => {
          setEditing(undefined);
          reload();
          toast.success("تأمین‌کننده ذخیره شد");
        }}
      />
      <ConfirmDialog
        open={!!removing}
        title="حذف تأمین‌کننده"
        message={
          (removing?.purchase_count ?? 0) > 0
            ? "این تأمین‌کننده در خریدها ثبت است و حذف نمی‌شود. برای کنار گذاشتن آن، غیرفعالش کنید."
            : `«${removing?.name ?? ""}» حذف شود؟`
        }
        confirmLabel="حذف"
        danger
        onClose={() => setRemoving(null)}
        onConfirm={remove}
      />
    </div>
  );
}

function SupplierModal({
  open,
  supplier,
  onClose,
  onSaved,
}: {
  open: boolean;
  supplier?: Supplier | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [f, setF] = useState<Supplier>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);
  const [seeded, setSeeded] = useState(false);
  if (open && !seeded) {
    setF(supplier ? { ...supplier } : { active: true });
    setErr(null);
    setSeeded(true);
  }
  if (!open && seeded) setSeeded(false);

  const set = <K extends keyof Supplier>(k: K, v: Supplier[K]) => setF((s) => ({ ...s, [k]: v }));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      await rpc("suppliers.save", {
        row: {
          ...(f.id ? { id: f.id } : {}),
          name: f.name ?? "",
          phone: f.phone || null,
          address: f.address || null,
          notes: f.notes || null,
          active: f.active !== false,
        },
      });
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} title={f.id ? `ویرایش ${f.name ?? ""}` : "تأمین‌کننده جدید"}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <Field label="نام" required error={err?.field === "name" ? err.message : null}>
          <Input autoFocus value={f.name ?? ""} onChange={(e) => set("name", e.target.value)} />
        </Field>
        <Field label="شماره تماس" error={err?.field === "phone" ? err.message : null}>
          <Input value={f.phone ?? ""} onChange={(e) => set("phone", e.target.value)} className="ltr text-left" />
        </Field>
        <Field label="آدرس">
          <Input value={f.address ?? ""} onChange={(e) => set("address", e.target.value)} />
        </Field>
        <Field label="یادداشت">
          <Textarea value={f.notes ?? ""} onChange={(e) => set("notes", e.target.value)} />
        </Field>
        <Field label="وضعیت">
          <Select value={f.active === false ? "0" : "1"} onChange={(e) => set("active", e.target.value === "1")}>
            <option value="1">فعال</option>
            <option value="0">غیرفعال</option>
          </Select>
        </Field>
        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={!f.name?.trim()}>
            ذخیره
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}
