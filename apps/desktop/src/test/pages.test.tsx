import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import InvoicesPage from "../pages/InvoicesPage";
import InvoiceDetailPage from "../pages/InvoiceDetailPage";
import CustomerDetailPage from "../pages/CustomerDetailPage";
import DashboardPage from "../pages/DashboardPage";
import { ToastProvider } from "../components/Toast";
import { AuthContext } from "../context/AuthContext";
import type { Permission } from "../lib/permissions";
import { addMonthsIso, todayIso } from "../lib/format";

const PERMS: Permission[] = [
  "sales.view",
  "sales.create",
  "sales.void",
  "customers.view",
  "customers.edit",
  "service.view",
  "service.edit",
  "reports.view",
];

const user = { id: "u1", username: "admin", full_name: "مدیر", role: "admin", permissions: PERMS };

function wrap(ui: React.ReactNode, path = "/") {
  return render(
    <ToastProvider>
      <AuthContext.Provider
        value={{
          user,
          locked: null,
          login: vi.fn(),
          logout: vi.fn(),
          can: (p: Permission) => PERMS.includes(p),
          refreshUser: vi.fn(),
        }}
      >
        <MemoryRouter initialEntries={[path]}>{ui}</MemoryRouter>
      </AuthContext.Provider>
    </ToastProvider>,
  );
}

const today = todayIso();

/** One row shaped exactly like `invoices.list` / `invoices.get` returns it. */
const invoice = {
  id: "inv-1",
  invoice_no: "INV-D01-00001",
  sale_date: today,
  amount: 95000,
  amount_usd: 1200.5,
  exchange_rate: 70,
  status: "completed",
  sync_state: "pending",
  notes: "تحویل همان روز",
  customer_id: "c-1",
  current_owner_id: "c-2",
  seller_id: "u1",
  seller_name: "مدیر",
  buyer_name: "احمد",
  buyer_phone: "0700123456",
  owner_name: "کریم",
  owner_phone: "0788999000",
  owner_national_id: "1401-55",
  is_transferred: true,
  transfer_count: 1,
  mc_brand: "نانو",
  mc_model: "City X",
  mc_color: "سیاه",
  mc_chassis_no: "CH-7781",
  mc_motor_no: "MT-99",
  mc_motor_power_w: 2000,
  mc_notes: null,
  bat_brand: "Volta",
  bat_model: null,
  bat_serial: "BT-5500",
  bat_chemistry: "lifepo4",
  bat_voltage: 60,
  bat_capacity_ah: 32,
  bat_count: 1,
  bat_warranty_months: 6,
  bat_warranty_end: addMonthsIso(today, 6),
  bat_warranty_state: "active",
  bat_notes: null,
  free_service_months: 12,
  free_service_visits: 3,
  free_service_end: addMonthsIso(today, 12),
  free_used: 1,
  free_remaining: 2,
  free_service_state: "available",
};

const customer = (id: string, name: string) => ({
  id,
  code: `C-D01-0000${id.slice(-1)}`,
  full_name: name,
  father_name: "محمود",
  phone: "0700123456",
  national_id: "1401-55",
  province: "کابل",
  address: "سرک ۵",
  notes: null,
  attachments: [{ id: "a-1", kind: "customer_photo", mime: "image/jpeg", bytes: 24 }],
});

const invoiceDetail = {
  invoice,
  buyer: customer("c-1", "احمد"),
  owner: customer("c-2", "کریم"),
  transfers: [
    {
      id: "t-1",
      transfer_date: today,
      note: "فروش به کریم",
      from_customer_id: "c-1",
      to_customer_id: "c-2",
      from_name: "احمد",
      to_name: "کریم",
    },
  ],
  visits: [
    { id: "v-1", visit_date: today, work_done: "آچارکشی", is_free: true, charge: 0, technician: "ولی", customer_name: "کریم" },
  ],
  attachments: [{ id: "a-2", kind: "invoice_paper", mime: "image/jpeg", bytes: 24 }],
  store: { store_name: "نانو کابل", store_phone: "0700000000" },
};

describe("pages render against the shapes the core returns", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockImplementation(async (_cmd: string, args: any) => {
      switch (args?.method) {
        case "invoices.list":
          return { rows: [invoice], total: 1, amount_sum: 95000, amount_usd_sum: 1200.5 };
        case "invoices.get":
          return invoiceDetail;
        case "attachments.get":
          return { id: "a-1", kind: "customer_photo", mime: "image/jpeg", data: "/9j/4AAQSkZJRg==" };
        case "customers.get":
          return {
            customer: { ...customer("c-2", "کریم"), invoice_count: 1, owned_count: 1, last_invoice_date: today },
            invoices_as_buyer: [invoice],
            invoices_as_owner: [invoice],
            invoices_previously_owned: [],
            visits: invoiceDetail.visits.map((v) => ({ ...v, invoice_id: "inv-1", invoice_no: invoice.invoice_no })),
            attachments: customer("c-2", "کریم").attachments,
            today,
          };
        case "reports.dashboard":
          return {
            today,
            amount_today: 95000,
            count_today: 1,
            amount_month: 155000,
            count_month: 2,
            customer_count: 4,
            visits_month: 5,
            recent: [invoice],
            series: [{ date: today, total: 95000, count: 1 }],
            expiring: {
              warranty: [{ ...invoice, end_date: addMonthsIso(today, 0) }],
              free_service: [{ ...invoice, end_date: addMonthsIso(today, 0) }],
            },
            sync: { conflicts: 0 },
          };
        case "settings.get":
          return { free_service_months: "12", free_service_visits: "3" };
        default:
          return {};
      }
    });
  });

  it("the invoice list shows the machine, both warranties and the free-visit count", async () => {
    wrap(<InvoicesPage />);
    expect(await screen.findByText("INV-D01-00001")).toBeInTheDocument();
    expect(screen.getByText("CH-7781")).toBeInTheDocument();
    expect(screen.getByText("BT-5500")).toBeInTheDocument();
    // "۱ از ۳" — one free visit used out of three.
    expect(screen.getByText("۱ از ۳")).toBeInTheDocument();
    expect(screen.getByText(/انتقال‌یافته/)).toBeInTheDocument();
    expect(screen.getByText(/۱ فاکتور — مجموع ۹۵٬۰۰۰ ؋/)).toBeInTheDocument();
    // The dollar side is shown next to the afghani one.
    expect(screen.getAllByText(/۱٬۲۰۰٫۵۰ \$/).length).toBeGreaterThan(0);
  });

  it("the invoice page shows the owner chain, the visit log and the sections", async () => {
    wrap(
      <Routes>
        <Route path="/invoices/:id" element={<InvoiceDetailPage />} />
      </Routes>,
      "/invoices/inv-1",
    );
    await waitFor(() => expect(screen.getByText(/INV-D01-00001/)).toBeInTheDocument());
    expect(screen.getByText("موترسایکل برقی")).toBeInTheDocument();
    // "باتری" is also a column header elsewhere on the page.
    expect(screen.getAllByText("باتری").length).toBeGreaterThan(0);
    expect(screen.getByText("زنجیره مالکیت")).toBeInTheDocument();
    // The chain ends at whoever has the machine now.
    expect(screen.getAllByText("کریم").length).toBeGreaterThan(0);
    // The chain starts at the first buyer, who is also shown on his own panel.
    expect(screen.getAllByText("خریدار اول").length).toBeGreaterThan(0);
    expect(screen.getAllByText("احمد").length).toBeGreaterThan(0);
    expect(screen.getByText("فروش به کریم")).toBeInTheDocument();
    expect(screen.getByText("سابقه آچارکشی")).toBeInTheDocument();
    expect(screen.getByText("ولی")).toBeInTheDocument();
    expect(screen.getByText("لیتیم فسفات (LiFePO4)")).toBeInTheDocument();
  });

  it("the customer page separates bought, owned and previously owned", async () => {
    wrap(
      <Routes>
        <Route path="/customers/:id" element={<CustomerDetailPage />} />
      </Routes>,
      "/customers/c-2",
    );
    await waitFor(() => expect(screen.getByText("کریم")).toBeInTheDocument());
    expect(screen.getByText(/خریده/)).toBeInTheDocument();
    expect(screen.getByText(/قبلاً مالک بوده/)).toBeInTheDocument();
    expect(screen.getByText("کابل")).toBeInTheDocument();
    expect(screen.getByText("عکس مشتری")).toBeInTheDocument();
    expect(screen.getByText("اسکنر انگشت وصل نیست")).toBeInTheDocument();
  });

  it("the dashboard shows today's takings and what is about to expire", async () => {
    wrap(<DashboardPage />);
    await waitFor(() => expect(screen.getByText("دریافتی امروز")).toBeInTheDocument());
    expect(screen.getByText("گرانتی‌های رو به ختم (۳۰ روز)")).toBeInTheDocument();
    expect(screen.getByText("آچارکشی رایگان رو به ختم (۳۰ روز)")).toBeInTheDocument();
    expect(screen.getByText("آخرین فاکتورها")).toBeInTheDocument();
  });
});
