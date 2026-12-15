import { useState } from "react";
import { useDebounced, useRpc } from "../lib/hooks";
import { formatDateTime, formatNumber } from "../lib/format";
import { AUDIT_ACTIONS, ENTITY_LABELS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { DateRangeFilter, presetRange, type Range } from "../components/DateRange";
import { SearchInput } from "../components/inputs";
import { Modal } from "../components/Modal";
import { ErrorBox, InfoRow, PageHeader } from "../components/ui";

function details(raw: string | null): Record<string, unknown> {
  if (!raw) return {};
  try {
    const v = JSON.parse(raw);
    return v && typeof v === "object" ? v : { value: v };
  } catch {
    return { value: raw };
  }
}

function summary(raw: string | null) {
  const d = details(raw);
  return Object.entries(d).filter(([, v]) => v !== null && v !== "").map(([k, v]) => `${k}: ${typeof v === "object" ? JSON.stringify(v) : v}`).join(" · ");
}

export default function AuditPage() {
  const [q, setQ] = useState("");
  const [preset, setPreset] = useState("7");
  const [range, setRange] = useState<Range>(presetRange("7"));
  const [open, setOpen] = useState<any | null>(null);
  const dq = useDebounced(q);
  const { data, loading, error } = useRpc<any[]>("audit.list", { q: dq, from: range.from, to: range.to, limit: 2000 });
  return (
    <div>
      <PageHeader title="گزارش رویدادها" subtitle={<>سابقه غیرقابل تغییر عملیات مهم همه کمپیوترها{data ? ` — ${formatNumber(data.length)} رویداد` : ""}</>} />
      <div className="mb-4 flex flex-wrap items-center gap-2">
        <SearchInput value={q} onChange={setQ} placeholder="کاربر، نوع رویداد، جزئیات..." />
        <DateRangeFilter preset={preset} range={range} onChange={(p, r) => { setPreset(p); setRange(r); }} />
      </div>
      <ErrorBox message={error} />
      <DataTable loading={loading} rows={data} onRowClick={setOpen} columns={[
        { key: "created_at", header: "زمان", render: (r) => formatDateTime(r.created_at) },
        { key: "username", header: "کاربر", render: (r) => <span className="ltr">{r.username ?? "سیستم"}</span> },
        { key: "action", header: "رویداد", render: (r) => <span className={r.action === "auth.login_failed" ? "font-semibold text-red-600" : ""}>{AUDIT_ACTIONS[r.action] ?? r.action}</span> },
        { key: "entity", header: "بخش", render: (r) => ENTITY_LABELS[r.entity] ?? r.entity ?? "" },
        { key: "details", header: "جزئیات", sortable: false, render: (r) => <span className="line-clamp-1 max-w-96 text-xs text-slate-500">{summary(r.details)}</span> },
        { key: "origin_device", header: "کمپیوتر", render: (r) => <span className="ltr font-mono text-xs">{(r.origin_device ?? "").slice(0, 8)}</span> },
      ]} />
      <Modal open={!!open} onClose={() => setOpen(null)} title="جزئیات رویداد">
        {open && <div>
          <InfoRow label="زمان">{formatDateTime(open.created_at)}</InfoRow>
          <InfoRow label="کاربر"><span className="ltr">{open.username ?? "سیستم"}</span></InfoRow>
          <InfoRow label="رویداد">{AUDIT_ACTIONS[open.action] ?? open.action} <span className="ltr text-xs text-slate-400">({open.action})</span></InfoRow>
          <InfoRow label="بخش">{ENTITY_LABELS[open.entity] ?? open.entity ?? "—"}</InfoRow>
          <InfoRow label="شناسه"><span className="ltr font-mono text-xs">{open.entity_id ?? "—"}</span></InfoRow>
          <InfoRow label="کمپیوتر"><span className="ltr font-mono text-xs">{open.origin_device}</span></InfoRow>
          <pre className="ltr mt-3 max-h-72 overflow-auto rounded-lg bg-slate-900 p-3 text-left text-xs text-slate-100">{JSON.stringify(details(open.details), null, 2)}</pre>
        </div>}
      </Modal>
    </div>
  );
}
