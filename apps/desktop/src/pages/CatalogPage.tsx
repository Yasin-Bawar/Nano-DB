import { useState } from "react";
import { Link } from "react-router-dom";
import { ArrowRight, Pencil, Plus, Trash2 } from "lucide-react";
import { useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits } from "../lib/format";
import { ConfirmDialog, Modal } from "../components/Modal";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, ErrorBox, Field, Input, PageHeader, Select, Tabs } from "../components/ui";

type Tab = "categories" | "brands";

interface Entry {
  id?: string;
  name_fa?: string | null;
  name_en?: string | null;
  name?: string | null;
  active?: boolean;
  part_count?: number;
}

/**
 * Categories and brands: the two short lists a part is filed under.
 *
 * They share one screen because they are the same shape of thing — a name, a
 * live/retired flag, and a count of the parts using it — and the store keeper
 * edits them perhaps once a month.
 */
export default function CatalogPage() {
  const { can } = useAuth();
  const [tab, setTab] = useState<Tab>("categories");
  const categories = useRpc<Entry[]>("categories.list");
  const brands = useRpc<Entry[]>("brands.list");
  const current = tab === "categories" ? categories : brands;

  return (
    <div>
      <PageHeader
        title="دسته‌بندی و برند"
        subtitle={
          <Link to="/parts" className="flex items-center gap-1 text-brand-700 hover:underline">
            <ArrowRight className="size-3.5" />
            فهرست قطعات
          </Link>
        }
      />
      <div className="mb-4">
        <Tabs
          value={tab}
          onChange={setTab}
          tabs={[
            { value: "categories", label: "دسته‌بندی‌ها", count: categories.data?.length },
            { value: "brands", label: "برندها", count: brands.data?.length },
          ]}
        />
      </div>
      <ErrorBox message={current.error} />
      <EntryList kind={tab} rows={current.data ?? []} editable={can("parts.edit")} onChanged={current.reload} />
    </div>
  );
}

function EntryList({
  kind,
  rows,
  editable,
  onChanged,
}: {
  kind: Tab;
  rows: Entry[];
  editable: boolean;
  onChanged: () => void;
}) {
  const toast = useToast();
  const [editing, setEditing] = useState<Entry | null | undefined>(undefined);
  const [removing, setRemoving] = useState<Entry | null>(null);
  const label = kind === "categories" ? "دسته‌بندی" : "برند";
  const nameOf = (e: Entry) => (kind === "categories" ? e.name_fa : e.name) ?? "";

  const remove = async () => {
    if (!removing?.id) return;
    try {
      await rpc(`${kind}.delete`, { id: removing.id });
      toast.success(`${label} حذف شد`);
      onChanged();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <Card
      title={`${label}‌ها`}
      actions={
        editable && (
          <Button variant="primary" size="sm" icon={<Plus className="size-3.5" />} onClick={() => setEditing(null)}>
            {label} جدید
          </Button>
        )
      }
      padded={false}
    >
      {rows.length === 0 ? (
        <p className="p-5 text-sm text-slate-500">هنوز {label}ی ثبت نشده است.</p>
      ) : (
        <ul className="divide-y divide-slate-100">
          {rows.map((e) => (
            <li key={e.id} className="flex items-center gap-3 px-5 py-3 text-sm">
              <div className="min-w-0">
                <div className={e.active === false ? "font-medium text-slate-400" : "font-medium"}>{nameOf(e)}</div>
                {kind === "categories" && e.name_en && <div className="ltr text-xs text-slate-400">{e.name_en}</div>}
              </div>
              {e.active === false && <Badge tone="slate">غیرفعال</Badge>}
              <span className="ms-auto text-xs text-slate-500">{faDigits(e.part_count ?? 0)} قطعه</span>
              {editable && (
                <>
                  <button
                    className="rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
                    title="ویرایش"
                    onClick={() => setEditing(e)}
                  >
                    <Pencil className="size-3.5" />
                  </button>
                  <button
                    className="rounded p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600"
                    title="حذف"
                    onClick={() => setRemoving(e)}
                  >
                    <Trash2 className="size-3.5" />
                  </button>
                </>
              )}
            </li>
          ))}
        </ul>
      )}

      <EntryModal
        kind={kind}
        entry={editing}
        open={editing !== undefined}
        onClose={() => setEditing(undefined)}
        onSaved={() => {
          setEditing(undefined);
          onChanged();
          toast.success(`${label} ذخیره شد`);
        }}
      />
      <ConfirmDialog
        open={!!removing}
        title={`حذف ${label}`}
        message={
          (removing?.part_count ?? 0) > 0
            ? `این ${label} روی ${faDigits(removing?.part_count ?? 0)} قطعه ثبت است و حذف نمی‌شود. برای کنار گذاشتن آن، غیرفعالش کنید.`
            : `«${removing ? nameOf(removing) : ""}» حذف شود؟`
        }
        confirmLabel="حذف"
        danger
        onClose={() => setRemoving(null)}
        onConfirm={remove}
      />
    </Card>
  );
}

function EntryModal({
  kind,
  entry,
  open,
  onClose,
  onSaved,
}: {
  kind: Tab;
  entry?: Entry | null;
  open: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const isCategory = kind === "categories";
  const label = isCategory ? "دسته‌بندی" : "برند";
  const nameField = isCategory ? "name_fa" : "name";
  const [f, setF] = useState<Entry>({});
  const [err, setErr] = useState<ApiError | null>(null);
  const [busy, setBusy] = useState(false);

  // `key` on the modal resets the form, so the state only has to be seeded on
  // the first render of each opening.
  const [seeded, setSeeded] = useState(false);
  if (open && !seeded) {
    setF(entry ? { ...entry } : { active: true });
    setErr(null);
    setSeeded(true);
  }
  if (!open && seeded) setSeeded(false);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setErr(null);
    try {
      const row: Record<string, unknown> = { active: f.active !== false };
      if (f.id) row.id = f.id;
      row[nameField] = (isCategory ? f.name_fa : f.name) ?? "";
      if (isCategory) row.name_en = f.name_en ?? null;
      await rpc(`${kind}.save`, { row });
      onSaved();
    } catch (e) {
      setErr(e as ApiError);
    } finally {
      setBusy(false);
    }
  };

  const value = (isCategory ? f.name_fa : f.name) ?? "";

  return (
    <Modal open={open} onClose={onClose} title={f.id ? `ویرایش ${label}` : `${label} جدید`}>
      <form onSubmit={submit} className="space-y-4">
        <ErrorBox message={err && !err.field ? err.message : null} />
        <Field label={`نام ${label}`} required error={err?.field === nameField ? err.message : null}>
          <Input
            autoFocus
            value={value}
            onChange={(e) => setF((s) => ({ ...s, [nameField]: e.target.value }))}
          />
        </Field>
        {isCategory && (
          <Field label="نام انگلیسی">
            <Input value={f.name_en ?? ""} onChange={(e) => setF((s) => ({ ...s, name_en: e.target.value }))} className="ltr text-left" />
          </Field>
        )}
        <Field label="وضعیت">
          <Select value={f.active === false ? "0" : "1"} onChange={(e) => setF((s) => ({ ...s, active: e.target.value === "1" }))}>
            <option value="1">فعال</option>
            <option value="0">غیرفعال</option>
          </Select>
        </Field>
        <div className="flex gap-2">
          <Button type="submit" variant="primary" loading={busy} disabled={!value.trim()}>
            ذخیره
          </Button>
          <Button onClick={onClose}>انصراف</Button>
        </div>
      </form>
    </Modal>
  );
}
