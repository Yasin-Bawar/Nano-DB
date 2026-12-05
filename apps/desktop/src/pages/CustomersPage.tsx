import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { Plus, Users } from "lucide-react";
import { useRpc, useDebounced } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { formatMoney, formatNumber } from "../lib/format";
import { DataTable } from "../components/DataTable";
import { SearchInput } from "../components/inputs";
import { Button, ErrorBox, PageHeader, Select } from "../components/ui";
import { CustomerForm } from "./CustomerForm";

export default function CustomersPage() {
  const { can } = useAuth();
  const navigate = useNavigate();
  const [q, setQ] = useState("");
  const [filter, setFilter] = useState("");
  const [open, setOpen] = useState(false);
  const dq = useDebounced(q);
  const { data, loading, error, reload } = useRpc<{ rows: any[]; total: number }>("customers.list", { q: dq, status: filter, limit: 500 });
  return (
    <div>
      <PageHeader
        title="مشتریان"
        subtitle={data ? `${formatNumber(data.total)} مشتری` : undefined}
        actions={<>
          <Select value={filter} onChange={(e) => setFilter(e.target.value)} className="w-40">
            <option value="">همه مشتریان</option>
            <option value="debtors">فقط باقی‌دارها</option>
          </Select>
          <SearchInput value={q} onChange={setQ} placeholder="نام، تلفن، تذکره یا کد..." autoFocus />
          {can("customers.edit") && <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => setOpen(true)}>مشتری جدید</Button>}
        </>}
      />
      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        onRowClick={(r) => navigate(`/customers/${r.id}`)}
        empty="مشتری‌ای پیدا نشد"
        columns={[
          { key: "code", header: "کد", render: (r) => <span className="ltr text-xs text-slate-500">{r.code}</span> },
          { key: "full_name", header: "نام", render: (r) => <span className="font-medium">{r.full_name}</span> },
          { key: "father_name", header: "نام پدر" },
          { key: "phone", header: "تلفن", render: (r) => <span className="ltr">{r.phone}</span> },
          { key: "national_id", header: "تذکره", render: (r) => <span className="ltr">{r.national_id ?? "—"}</span> },
          { key: "total_sales", header: "مجموع خرید", align: "end", render: (r) => <span className="num">{formatMoney(r.total_sales)}</span> },
          { key: "balance", header: "باقی‌داری", align: "end", render: (r) => <span className={r.balance > 0 ? "font-semibold text-red-600 num" : "text-slate-400 num"}>{formatMoney(r.balance)}</span> },
        ]}
      />
      {!loading && data?.rows.length === 0 && !q && <div className="mt-4 text-center text-sm text-slate-400"><Users className="mx-auto mb-2 size-8" /> با دکمه «مشتری جدید» اولین مشتری را ثبت کنید.</div>}
      <CustomerForm open={open} onClose={() => setOpen(false)} onSaved={(c) => { setOpen(false); reload(); navigate(`/customers/${c.id}`); }} />
    </div>
  );
}
