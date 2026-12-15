import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Package, Plus, ScanLine, Tags } from "lucide-react";
import { useDebounced, useHotkey, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatMoney, formatNumber } from "../lib/format";
import { STOCK_STATE, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { SearchInput } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Badge, Button, ErrorBox, EmptyState, PageHeader, Select, StatusBadge } from "../components/ui";
import LabelPrintButton from "../components/LabelPrintButton";
import PartForm, { type PartRow } from "./PartForm";

/// What the ledger says about a part right now, turned into the three words
/// the store keeper cares about.
function stockState(row: { on_hand: number; min_stock: number | null }) {
  if (row.on_hand <= 0) return "out";
  if ((row.min_stock ?? 0) > 0 && row.on_hand <= (row.min_stock ?? 0)) return "low";
  return "ok";
}

/**
 * The catalog, filtered.
 *
 * The motorcycles arrive from China in pieces, so the store house keeps two
 * kinds of thing that must not be confused: parts the workers build with, and
 * parts the shop sells or repairs with. These are two views of one catalog —
 * a part marked `both` appears on either, because it is one part serving two
 * purposes rather than two rows with two barcodes and two stock figures.
 *
 * `motorcycle` shows the finished machines, which are stock like anything else.
 */
export default function PartsPage({
  purpose,
  itemKind = "part",
  title,
  blurb,
}: {
  purpose?: "assembly" | "shop";
  itemKind?: "part" | "motorcycle";
  title?: string;
  blurb?: string;
} = {}) {
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [q, setQ] = useState("");
  const [categoryId, setCategoryId] = useState("");
  const [brandId, setBrandId] = useState("");
  const [stock, setStock] = useState("");
  const [includeInactive, setIncludeInactive] = useState(false);
  const [editing, setEditing] = useState<PartRow | null | undefined>(undefined);
  const dq = useDebounced(q);

  const categories = useRpc<any[]>("categories.list");
  const brands = useRpc<any[]>("brands.list");
  const { data, loading, error, reload } = useRpc<{ rows: any[]; total: number }>("parts.list", {
    q: dq,
    category_id: categoryId || null,
    brand_id: brandId || null,
    stock_state: stock || null,
    include_inactive: includeInactive,
    purpose: purpose ?? null,
    item_kind: itemKind,
    limit: 500,
  });

  // F3 is the catalog's key everywhere in the application; Ctrl+F is handled
  // by `SearchInput` itself.
  useHotkey("F3", () => document.querySelector<HTMLInputElement>("input[data-search]")?.focus());

  /**
   * A USB barcode scanner behaves like a keyboard: it types the number and
   * presses Enter. So the search box doubles as the scanner input — pressing
   * Enter on something that is exactly one part's number opens that part
   * instead of leaving the clerk to click the single row.
   */
  const scan = async () => {
    const needle = q.trim();
    if (!needle) return;
    try {
      const { part } = await rpc<{ part: PartRow | null }>("parts.lookup", { q: needle });
      if (part?.id) {
        navigate(`/parts/${part.id}`);
        setQ("");
      }
    } catch (e) {
      // A short or empty needle is not a scan; the list search still applies.
      if ((e as ApiError).code !== "VALIDATION") toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title={title ?? "قطعات"}
        subtitle={
          <span>
            {data ? `${formatNumber(data.total)} ${itemKind === "motorcycle" ? "مدل" : "قطعه"}` : ""}
            {blurb && <span className="block text-xs text-slate-400">{blurb}</span>}
          </span>
        }
        actions={
          <>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                scan();
              }}
            >
              <SearchInput value={q} onChange={setQ} placeholder="نام، کود پرزه، بارکد یا مدل..." autoFocus />
            </form>
            {/* Labels for everything the filters currently show: after a
                delivery the store keeper wants a sheet, not one sticker at a
                time. */}
            {!!data?.rows.length && <LabelPrintButton ids={data.rows.map((r) => r.id)} label="چاپ لیبل‌ها" />}
            {can("parts.edit") && (
              <>
                <Button icon={<Tags className="size-4" />} onClick={() => navigate("/catalog")}>
                  دسته‌بندی و برند
                </Button>
                <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setEditing(null)}>
                  {itemKind === "motorcycle" ? "مدل جدید" : "قطعه جدید"}
                </Button>
              </>
            )}
          </>
        }
      />

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <Select value={categoryId} onChange={(e) => setCategoryId(e.target.value)} className="w-48">
          <option value="">همه دسته‌بندی‌ها</option>
          {(categories.data ?? []).map((c) => (
            <option key={c.id} value={c.id}>
              {c.name_fa}
            </option>
          ))}
        </Select>
        <Select value={brandId} onChange={(e) => setBrandId(e.target.value)} className="w-48">
          <option value="">همه برندها</option>
          {(brands.data ?? []).map((b) => (
            <option key={b.id} value={b.id}>
              {b.name}
            </option>
          ))}
        </Select>
        <Select value={stock} onChange={(e) => setStock(e.target.value)} className="w-48">
          <option value="">هر موجودی</option>
          <option value="low">موجودی کم</option>
          <option value="out">تمام شده</option>
          <option value="in">موجود</option>
        </Select>
        <label className="flex items-center gap-2 text-sm text-slate-600">
          <input type="checkbox" checked={includeInactive} onChange={(e) => setIncludeInactive(e.target.checked)} />
          نمایش قطعات غیرفعال
        </label>
        <span className="ms-auto flex items-center gap-1.5 text-xs text-slate-400">
          <ScanLine className="size-4" />
          بارکد را بخوانید و Enter بزنید
        </span>
      </div>

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/parts/${r.id}`)}
        empty="قطعه‌ای پیدا نشد"
        rowClassName={(r) => (r.active ? "" : "opacity-50")}
        columns={[
          { key: "sku", header: "کود پرزه", render: (r) => <span className="ltr text-xs font-medium">{r.sku ?? "—"}</span> },
          {
            key: "name_fa",
            header: "نام",
            sortable: true,
            render: (r) => (
              <div>
                <div className="font-medium">{r.name_fa}</div>
                {r.name_en && <div className="ltr text-xs text-slate-400">{r.name_en}</div>}
              </div>
            ),
          },
          { key: "category_name", header: "دسته‌بندی", render: (r) => r.category_name ?? "—" },
          { key: "brand_name", header: "برند", render: (r) => r.brand_name ?? "—" },
          {
            key: "on_hand",
            header: "موجودی",
            align: "end",
            sortable: true,
            render: (r) => (
              <span className="num font-semibold">
                {faDigits(r.on_hand)} <span className="text-xs font-normal text-slate-400">{UNITS[r.unit] ?? ""}</span>
              </span>
            ),
          },
          {
            key: "state",
            header: "وضعیت",
            sortValue: (r) => stockState(r),
            render: (r) => <StatusBadge map={STOCK_STATE} value={stockState(r)} />,
          },
          {
            key: "min_stock",
            header: "حد اقل",
            align: "end",
            render: (r) => (r.min_stock ? faDigits(r.min_stock) : "—"),
          },
          {
            key: "storage_location",
            header: "محل",
            render: (r) => (r.storage_location ? <span className="ltr text-xs">{r.storage_location}</span> : "—"),
          },
          {
            key: "last_cost",
            header: "آخرین خرید",
            align: "end",
            render: (r) => (r.last_cost ? formatMoney(r.last_cost) : "—"),
          },
          {
            key: "active",
            header: "",
            render: (r) => (r.active ? null : <Badge tone="slate">غیرفعال</Badge>),
          },
        ]}
      />

      {!loading && data?.rows.length === 0 && !q && !categoryId && !brandId && !stock && (
        <EmptyState
          icon={<Package className="size-8" />}
          title={itemKind === "motorcycle" ? "هنوز مدلی ثبت نشده" : "هنوز قطعه‌ای ثبت نشده"}
        >
          {itemKind === "motorcycle"
            ? "مدل موترسایکل را ثبت کنید تا در گزارش تولید روزانه قابل انتخاب باشد و موترسایکل‌های ساخته‌شده به موجودی اضافه شود."
            : "با «قطعه جدید» اولین پرزه را ثبت کنید. موجودی بعد از ثبت رسید یا موجودی اولیه نشان داده می‌شود."}
        </EmptyState>
      )}

      <PartForm
        open={editing !== undefined}
        part={editing ?? (editing === null ? { purpose: purpose ?? "shop", item_kind: itemKind } : undefined)}
        onClose={() => setEditing(undefined)}
        onSaved={(p) => {
          setEditing(undefined);
          reload();
          toast.success("قطعه ذخیره شد");
          if (p.id) navigate(`/parts/${p.id}`);
        }}
      />
    </div>
  );
}
