import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Plus, Users } from "lucide-react";
import { useRpc, useDebounced } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { faDigits, formatDate, formatMoney, formatNumber } from "../lib/format";
import { DataTable } from "../components/DataTable";
import { SearchInput } from "../components/inputs";
import { useCardReader } from "../lib/nfc";
import { Button, ErrorBox, PageHeader } from "../components/ui";
import { CustomerModal } from "./CustomerModal";

export default function CustomersPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const [q, setQ] = useState("");
  // The person at the counter has the card in his hand and nothing else: no
  // name spelled the way the shop spelled it, often no telephone. A tap puts
  // the number in the same box a name would go in, and the search finds
  // whoever owns that machine now.
  useCardReader((uid) => setQ(uid));
  const [open, setOpen] = useState(false);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<{ rows: any[]; total: number }>("customers.list", {
    q: dq,
    limit: 500,
  });
  return (
    <div>
      <PageHeader
        title="مشتریان"
        subtitle={data ? `${formatNumber(data.total)} مشتری` : undefined}
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="نام، تلفن، تذکره، کد یا کارت NFC..." autoFocus />
            {can("customers.edit") && (
              <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setOpen(true)}>
                مشتری جدید
              </Button>
            )}
          </>
        }
      />
      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/customers/${r.id}`)}
        empty="مشتری‌ای پیدا نشد"
        columns={[
          { key: "code", header: "کد", render: (r) => <span className="ltr text-xs text-slate-500">{r.code}</span> },
          { key: "full_name", header: "نام", sortable: true, render: (r) => <span className="font-medium">{r.full_name}</span> },
          { key: "father_name", header: "نام پدر", render: (r) => r.father_name ?? "—" },
          { key: "phone", header: "تلفن", render: (r) => <span className="ltr">{r.phone}</span> },
          { key: "national_id", header: "تذکره", render: (r) => <span className="ltr">{r.national_id ?? "—"}</span> },
          { key: "province", header: "ولایت", render: (r) => r.province ?? "—" },
          {
            key: "invoice_count",
            header: "فاکتورها",
            align: "end",
            sortable: true,
            render: (r) => faDigits(r.invoice_count),
          },
          {
            key: "owned_count",
            header: "موترسایکل فعلی",
            align: "end",
            sortable: true,
            render: (r) => faDigits(r.owned_count),
          },
          {
            key: "sale_count",
            header: "خرید پرزه",
            align: "center",
            render: (r) => (r.sale_count ? faDigits(r.sale_count) : <span className="text-slate-300">—</span>),
          },
          {
            key: "balance",
            header: "بدهی",
            align: "end",
            // Zero is a dash rather than ۰ افغانی: owing nothing is the normal
            // case and should not read as a figure.
            render: (r) =>
              r.balance ? (
                <span className={r.balance > 0 ? "num font-medium text-amber-700" : "num text-emerald-700"}>
                  {formatMoney(Math.abs(r.balance))}
                  {r.balance < 0 ? " (پیش‌پرداخت)" : ""}
                </span>
              ) : (
                <span className="text-slate-300">—</span>
              ),
          },
          {
            key: "last_invoice_date",
            header: "آخرین خرید",
            sortable: true,
            sortValue: (r) => r.last_invoice_date ?? "",
            render: (r) => (r.last_invoice_date ? formatDate(r.last_invoice_date) : "—"),
          },
        ]}
      />
      {!loading && data?.rows.length === 0 && !q && (
        <div className="mt-4 text-center text-sm text-slate-400">
          <Users className="mx-auto mb-2 size-8" /> مشتریان با ثبت اولین فاکتور به صورت خودکار اضافه می‌شوند.
        </div>
      )}
      <CustomerModal
        open={open}
        onClose={() => setOpen(false)}
        onSaved={(c) => {
          setOpen(false);
          reload();
          navigate(`/customers/${c.id}`);
        }}
      />
    </div>
  );
}
