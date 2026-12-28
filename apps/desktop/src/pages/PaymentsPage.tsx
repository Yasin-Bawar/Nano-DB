import { useState } from "react";
import { HandCoins, Undo2, Wallet } from "lucide-react";
import { useDebounced, useRpc } from "../lib/hooks";
import { useAuth } from "../context/AuthContext";
import { ApiError, rpc } from "../lib/api";
import { faDigits, formatDate, formatMoney } from "../lib/format";
import { PAYMENT_DIRECTIONS, PAYMENT_METHODS } from "../lib/labels";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { DateRangeFilter, presetRange } from "../components/DateRange";
import { SearchInput } from "../components/inputs";
import { useToast } from "../components/Toast";
import { Badge, Button, Card, ErrorBox, PageHeader, Tabs } from "../components/ui";
import PaymentForm from "./PaymentForm";

interface Payment {
  id: string;
  doc_no: string;
  payment_date: string;
  direction: string;
  party_kind: string;
  party_id: string;
  party_name: string;
  amount: number;
  method: string;
  note?: string | null;
  reversed?: boolean;
  recorded_by_name?: string | null;
}

/**
 * Every receipt and every payment, in one list.
 *
 * Nothing here can be edited or deleted. A mistake is undone by «برگشت», which
 * writes the opposite payment and leaves both in the record — so a receipt
 * already in a customer's hand always matches something in the system.
 */
export default function PaymentsPage() {
  const { can } = useAuth();
  const toast = useToast();
  const [tab, setTab] = useState<"all" | "in" | "out">("all");
  const [q, setQ] = useState("");
  const [preset, setPreset] = useState("30");
  const [range, setRange] = useState(presetRange("30"));
  const [taking, setTaking] = useState<"in" | "out" | null>(null);
  const [reversing, setReversing] = useState<Payment | null>(null);
  const dq = useDebounced(q);

  const { data, loading, error, reload } = useRpc<{
    rows: Payment[];
    received: number;
    paid: number;
  }>("payments.list", {
    q: dq,
    from: range.from,
    to: range.to,
    direction: tab === "all" ? null : tab,
  });

  const reverse = async (reason: string) => {
    if (!reversing) return;
    try {
      await rpc("payments.reverse", { id: reversing.id, note: reason });
      toast.success("پرداخت برگشت داده شد");
      reload();
    } catch (e) {
      toast.error((e as ApiError).message);
    }
  };

  return (
    <div>
      <PageHeader
        title="دریافت و پرداخت"
        subtitle="پولی که از مشتری گرفته شده و پولی که به تأمین‌کننده داده شده"
        actions={
          <>
            <SearchInput value={q} onChange={setQ} placeholder="نام، شماره سند یا یادداشت..." />
            {can("payments.edit") && (
              <>
                <Button variant="primary" icon={<HandCoins className="size-4" />} onClick={() => setTaking("in")}>
                  دریافت از مشتری
                </Button>
                <Button icon={<Wallet className="size-4" />} onClick={() => setTaking("out")}>
                  پرداخت به تأمین‌کننده
                </Button>
              </>
            )}
          </>
        }
      />

      <div className="mb-4">
        <DateRangeFilter
          preset={preset}
          range={range}
          onChange={(p, r) => {
            setPreset(p);
            setRange(r);
          }}
        />
      </div>

      <div className="mb-4 grid gap-3 sm:grid-cols-2">
        <Card>
          <div className="text-sm text-slate-500">دریافت شده در این دوره</div>
          <div className="num text-2xl font-bold text-emerald-700">{formatMoney(data?.received ?? 0)}</div>
        </Card>
        <Card>
          <div className="text-sm text-slate-500">پرداخت شده در این دوره</div>
          <div className="num text-2xl font-bold text-amber-700">{formatMoney(data?.paid ?? 0)}</div>
        </Card>
      </div>

      <Tabs
        value={tab}
        onChange={setTab}
        tabs={[
          { value: "all", label: "همه" },
          { value: "in", label: "دریافت‌ها" },
          { value: "out", label: "پرداخت‌ها" },
        ]}
      />

      <ErrorBox message={error} />
      <DataTable
        loading={loading}
        rows={data?.rows}
        empty="در این دوره پرداختی ثبت نشده است"
        rowClassName={(r) => (r.reversed ? "opacity-50 line-through" : "")}
        columns={[
          { key: "payment_date", header: "تاریخ", render: (r) => formatDate(r.payment_date) },
          {
            key: "doc_no",
            header: "سند",
            render: (r) => <span className="ltr text-xs text-slate-500">{r.doc_no}</span>,
          },
          {
            key: "party_name",
            header: "طرف حساب",
            render: (r) => (
              <div>
                <div className="font-medium">{r.party_name}</div>
                {r.note && <div className="text-xs text-slate-500">{r.note}</div>}
              </div>
            ),
          },
          {
            key: "direction",
            header: "جهت",
            render: (r) => {
              const d = PAYMENT_DIRECTIONS[r.direction];
              return <Badge tone={d?.tone ?? "slate"}>{d?.label ?? r.direction}</Badge>;
            },
          },
          { key: "method", header: "روش", render: (r) => PAYMENT_METHODS[r.method] ?? r.method },
          {
            key: "amount",
            header: "مبلغ",
            align: "end",
            render: (r) => <span className="num font-medium">{formatMoney(r.amount)}</span>,
          },
          {
            key: "actions",
            header: "",
            render: (r) =>
              can("payments.edit") && !r.reversed ? (
                <Button size="sm" icon={<Undo2 className="size-3.5" />} onClick={() => setReversing(r)}>
                  برگشت
                </Button>
              ) : r.reversed ? (
                <span className="text-xs text-slate-400">برگشت شده</span>
              ) : null,
          },
        ]}
        footer={
          data?.rows.length ? (
            <tr className="border-t-2 border-slate-200 bg-slate-50 font-bold">
              <td className="px-3 py-2" colSpan={5}>
                {faDigits(data.rows.length)} سند
              </td>
              <td className="num px-3 py-2 text-end">{formatMoney(data.received - data.paid)}</td>
              <td />
            </tr>
          ) : undefined
        }
      />

      <PaymentForm
        open={taking !== null}
        direction={taking ?? "in"}
        party={null}
        onClose={() => setTaking(null)}
        onSaved={() => {
          setTaking(null);
          reload();
        }}
      />
      <ConfirmDialog
        open={!!reversing}
        title="برگشت پرداخت"
        message={
          reversing
            ? `سند ${reversing.doc_no} به مبلغ ${formatMoney(reversing.amount)} برگشت داده می‌شود. سند اصلی حذف نمی‌شود؛ یک سند مخالف ثبت می‌گردد.`
            : ""
        }
        confirmLabel="برگشت بده"
        danger
        requireReason
        onClose={() => setReversing(null)}
        onConfirm={async (reason) => {
          setReversing(null);
          await reverse(reason);
        }}
      />
    </div>
  );
}
