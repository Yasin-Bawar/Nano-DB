import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { ArrowLeftRight, Download, Minus, Truck, Undo2 } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { faDigits, formatDate, formatNumber } from "../lib/format";
import { DOC_KINDS, UNITS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { SearchInput } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Button, EmptyState, ErrorBox, PageHeader, Select, StatusBadge, Tabs } from "../components/ui";
import StockDocForm, { type DocKind } from "./StockDocForm";

type Tab = "docs" | "movements";

/**
 * Everything that has happened to stock, and the four buttons that make it
 * happen.
 *
 * Two views of the same facts: the documents a person created, and the ledger
 * rows they produced. The ledger is the permanent record — a move appears
 * twice there, once leaving and once arriving — while the document list is how
 * a person remembers what they did.
 */
export default function MovementsPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const toast = useToast();
  const [tab, setTab] = useState<Tab>("docs");
  const [q, setQ] = useState("");
  const [kind, setKind] = useState("");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState<Range>(presetRange("30"));
  const [form, setForm] = useState<DocKind | null>(null);
  const dq = useDebounced(q);

  const params = { q: dq, kind: kind || null, from: range.from, to: range.to, limit: 500 };
  const docs = useRpc<{ rows: any[]; total: number }>("stock.docs", params, tab === "docs");
  const moves = useRpc<{ rows: any[]; total: number }>("stock.movements", params, tab === "movements");
  const current = tab === "docs" ? docs : moves;

  // Dispatch is not here: goods reach the shop through a request the owner
  // approves, so the button sends the manager to that screen instead of
  // moving stock behind the owner's back.
  const actions: { kind: DocKind; label: string; icon: React.ElementType }[] = [
    { kind: "receipt", label: "رسید جنس", icon: Download },
    { kind: "return_to_warehouse", label: "برگشت از فروشگاه", icon: Undo2 },
    { kind: "adjustment", label: "تصحیح / ضایعات", icon: Minus },
  ];

  return (
    <div>
      <PageHeader
        title="حرکات انبار"
        subtitle={current.data ? `${formatNumber(current.data.total)} مورد` : undefined}
        actions={
          can("stock.move") && (
            <>
              <Button variant="primary" icon={<Truck className="size-4" />} onClick={() => navigate("/transfers")}>
                ارسال به فروشگاه
              </Button>
              {actions.map((a) => (
                <Button key={a.kind} icon={<a.icon className="size-4" />} onClick={() => setForm(a.kind)}>
                  {a.label}
                </Button>
              ))}
            </>
          )
        }
      />

      <div className="mb-4">
        <Tabs
          value={tab}
          onChange={setTab}
          tabs={[
            { value: "docs", label: "اسناد", count: docs.data?.total },
            { value: "movements", label: "دفتر انبار", count: moves.data?.total },
          ]}
        />
      </div>

      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="شماره سند، نام کارگر، قطعه..." />
        <Select value={kind} onChange={(e) => setKind(e.target.value)} className="w-56">
          <option value="">همه انواع</option>
          {Object.entries(DOC_KINDS).map(([k, v]) => (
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

      <ErrorBox message={current.error} />

      {tab === "docs" ? (
        <DataTable
          loading={docs.loading}
          rows={docs.data?.rows}
          onRowClick={(r) => navigate(`/movements/${r.id}`)}
          empty="سندی در این بازه نیست"
          columns={[
            { key: "doc_no", header: "شماره", render: (r) => <span className="ltr text-xs font-medium">{r.doc_no}</span> },
            { key: "doc_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.doc_date) },
            { key: "kind", header: "نوع", render: (r) => <StatusBadge map={DOC_KINDS} value={r.kind} /> },
            {
              key: "worker_name",
              header: "کارگر / مسیر",
              render: (r) =>
                r.worker_name ? (
                  <span className="font-medium">{r.worker_name}</span>
                ) : (
                  <span className="text-slate-500">
                    {r.from_name ?? r.supplier_name ?? "—"} ← {r.to_name ?? "—"}
                  </span>
                ),
            },
            { key: "part_count", header: "قطعات", align: "end", render: (r) => faDigits(r.part_count) },
            { key: "total_qty", header: "تعداد", align: "end", sortable: true, render: (r) => faDigits(r.total_qty) },
            { key: "note", header: "یادداشت", render: (r) => <span className="text-xs text-slate-500">{r.note ?? "—"}</span> },
          ]}
        />
      ) : (
        <DataTable
          loading={moves.loading}
          rows={moves.data?.rows}
          onRowClick={(r) => navigate(`/movements/${r.doc_id}`)}
          empty="حرکتی در این بازه نیست"
          columns={[
            { key: "doc_date", header: "تاریخ", sortable: true, render: (r) => formatDate(r.doc_date) },
            { key: "doc_no", header: "سند", render: (r) => <span className="ltr text-xs">{r.doc_no}</span> },
            { key: "kind", header: "نوع", render: (r) => <StatusBadge map={DOC_KINDS} value={r.kind} /> },
            {
              key: "part_name",
              header: "قطعه",
              render: (r) => (
                <div>
                  <div className="font-medium">{r.part_name}</div>
                  <div className="ltr text-xs text-slate-400">{r.sku ?? ""}</div>
                </div>
              ),
            },
            { key: "location_name", header: "محل", render: (r) => r.location_name ?? "—" },
            {
              key: "qty_delta",
              header: "تغییر",
              align: "end",
              sortable: true,
              // The sign is the whole point: this row either put stock in a
              // place or took it out.
              render: (r) => (
                <span className={r.qty_delta > 0 ? "num font-semibold text-emerald-700" : "num font-semibold text-red-700"}>
                  {r.qty_delta > 0 ? "+" : "−"}
                  {faDigits(Math.abs(r.qty_delta))} <span className="text-xs font-normal text-slate-400">{UNITS[r.unit] ?? ""}</span>
                </span>
              ),
            },
            { key: "worker_name", header: "کارگر", render: (r) => r.worker_name ?? "—" },
          ]}
        />
      )}

      {!current.loading && current.data?.rows.length === 0 && (
        <EmptyState icon={<ArrowLeftRight className="size-8" />} title="هنوز حرکتی ثبت نشده">
          با «رسید جنس» موجودی اولیه را وارد کنید. برای فرستادن جنس به فروشگاه، از «ارسال به فروشگاه» درخواست ثبت کنید؛
          پس از تأیید مالک، اقلام جابه‌جا می‌شود.
        </EmptyState>
      )}

      {form && (
        <StockDocForm
          kind={form}
          open
          onClose={() => setForm(null)}
          onSaved={(doc) => {
            setForm(null);
            docs.reload();
            moves.reload();
            toast.success(`سند ${doc.doc_no} ثبت شد`);
            navigate(`/movements/${doc.id}`);
          }}
        />
      )}
    </div>
  );
}
