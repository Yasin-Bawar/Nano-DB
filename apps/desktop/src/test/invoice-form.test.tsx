import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const navigate = vi.fn();
vi.mock("react-router-dom", async () => {
  const actual = await vi.importActual<typeof import("react-router-dom")>("react-router-dom");
  return { ...actual, useNavigate: () => navigate };
});

import NewInvoicePage from "../pages/NewInvoicePage";
import { ToastProvider } from "../components/Toast";
import { AuthContext } from "../context/AuthContext";
import { addMonthsIso, formatDate, todayIso } from "../lib/format";
import type { Permission } from "../lib/permissions";

const user = {
  id: "u1",
  username: "admin",
  full_name: "مدیر",
  role: "admin",
  permissions: ["sales.create", "sales.view", "customers.edit", "customers.view"] as Permission[],
};

function renderPage() {
  return render(
    <ToastProvider>
      <AuthContext.Provider
        value={{
          user,
          locked: null,
          login: vi.fn(),
          logout: vi.fn(),
          can: (p: Permission) => user.permissions.includes(p),
          refreshUser: vi.fn(),
        }}
      >
        <MemoryRouter>
          <NewInvoicePage />
        </MemoryRouter>
      </AuthContext.Provider>
    </ToastProvider>,
  );
}

/**
 * Find the input of the `<Field>` carrying exactly this label.
 *
 * Matched against the label's own caption rather than the accessible name:
 * `Field` puts the required asterisk and the hint inside the `<label>`, and
 * "شماره تماس" is a prefix of "شماره تماس دوم", so neither exact nor substring
 * matching on the whole label works.
 */
function field(label: string) {
  const captions = Array.from(document.querySelectorAll("label > span:first-child"));
  const caption = captions.find((s) => s.textContent?.replace(/\s*\*\s*$/, "").trim() === label);
  if (!caption) throw new Error(`no field labelled "${label}"`);
  const input = caption.parentElement?.querySelector("input, textarea, select");
  if (!input) throw new Error(`field "${label}" has no control`);
  return input as HTMLInputElement;
}

/**
 * Fill everything the form insists on. Notes and the second phone are left
 * blank on purpose: those are the only optional fields, and a test that filled
 * them would not notice if they became mandatory by accident.
 */
async function fillRequired(ui: ReturnType<typeof userEvent.setup>) {
  for (const [label, value] of [
    ["نام کامل", "احمد"],
    ["نام پدر", "محمود"],
    ["نام پدرکلان", "رحیم"],
    ["شماره تماس", "0700123456"],
    ["شماره تذکره", "1401-99"],
    ["ولایت", "کابل"],
    ["آدرس", "سرک ۵"],
    ["نوع", "نانو"],
    ["مدل", "City X"],
    ["رنگ", "سیاه"],
    ["شماره شاسی", "ch-7781"],
    ["شماره موتور", "mt-99"],
    ["قدرت موتور (وات)", "2000"],
    ["نوع باتری", "Volta"],
    ["مدل باتری", "V60"],
    ["شماره سریال باتری", "bt-5500"],
    ["ظرفیت (Ah)", "32"],
  ] as const) {
    await ui.click(field(label));
    await ui.paste(value);
  }
}

describe("new invoice form", () => {
  beforeEach(() => {
    invoke.mockReset();
    navigate.mockReset();
    invoke.mockImplementation(async (_cmd: string, args: any) => {
      switch (args?.method) {
        case "settings.get":
          return { free_service_months: "12", free_service_visits: "3" };
        case "invoices.create":
          return { invoice: { id: "inv-1", invoice_no: "INV-D01-00001", customer_id: "c-1" } };
        default:
          return {};
      }
    });
  });

  it("shows the expiry dates the server will store, before saving", async () => {
    renderPage();
    const today = todayIso();
    // Defaults: 12 months of battery warranty and 12 of free tune-ups. The
    // hints under each field preview the date the core will store.
    await waitFor(() => expect(screen.getAllByText(`تا ${formatDate(addMonthsIso(today, 12))}`).length).toBe(2));
    // The sale date defaults to today but stays editable: a shop that falls
    // behind has to be able to enter yesterday's invoices.
    expect(screen.getByText("خودکار روی امروز — برای ثبت فاکتورهای قدیمی تغییر دهید")).toBeInTheDocument();
  });

  it("sends the customer and the goods as one invoices.create call", async () => {
    const ui = userEvent.setup({ delay: null });
    renderPage();
    await waitFor(() => expect(invoke).toHaveBeenCalled());

    await fillRequired(ui);

    // The rate converts the dollars into afghani as they are typed.
    await ui.click(field("نرخ تبادله (افغانی برای ۱ دالر)"));
    await ui.paste("70");
    await ui.click(field("مبلغ دریافت‌شده (دالر)"));
    await ui.paste("1200");
    expect(field("مبلغ دریافت‌شده (افغانی)")).toHaveValue("۸۴٬۰۰۰");

    await ui.click(screen.getAllByRole("button", { name: /ثبت فاکتور/ })[0]);

    await waitFor(() => {
      const call = invoke.mock.calls.find((c) => c[1]?.method === "invoices.create");
      expect(call).toBeTruthy();
      const params = call![1].params;
      // A brand-new buyer travels with the invoice rather than being saved first.
      expect(params.customer_id).toBeUndefined();
      expect(params.customer).toMatchObject({
        full_name: "احمد",
        father_name: "محمود",
        phone: "0700123456",
        national_id: "1401-99",
        province: "کابل",
      });
      expect(params.row).toMatchObject({
        mc_brand: "نانو",
        mc_model: "City X",
        mc_chassis_no: "ch-7781",
        bat_serial: "bt-5500",
        amount: 84000,
        amount_usd: 1200,
        exchange_rate: 70,
        bat_warranty_months: 12,
        free_service_months: 12,
        free_service_visits: 3,
      });
      // The dates and the number are the server's business, never sent.
      expect(params.row).not.toHaveProperty("sale_date");
      expect(params.row).not.toHaveProperty("invoice_no");
      expect(params.row).not.toHaveProperty("bat_warranty_end");
      // The motorcycle has no warranty of its own any more.
      expect(params.row).not.toHaveProperty("mc_warranty_months");
    });

    await waitFor(() => expect(navigate).toHaveBeenCalledWith("/invoices/inv-1?print=1"));
  }, 30_000);

  it("refuses to save until every required field is filled", async () => {
    const ui = userEvent.setup({ delay: null });
    renderPage();
    await waitFor(() => expect(invoke).toHaveBeenCalled());

    // Nothing typed at all: it stops at the first gap and never calls the core.
    await ui.click(screen.getAllByRole("button", { name: /ثبت فاکتور/ })[0]);
    expect(await screen.findAllByText("نام کامل الزامی است")).not.toHaveLength(0);
    expect(invoke.mock.calls.some((c) => c[1]?.method === "invoices.create")).toBe(false);

    // Everything but the money is filled: it now stops on the rate.
    await fillRequired(ui);
    await ui.click(screen.getAllByRole("button", { name: /ثبت فاکتور/ })[0]);
    expect(await screen.findAllByText("نرخ تبادله الزامی است")).not.toHaveLength(0);
    expect(invoke.mock.calls.some((c) => c[1]?.method === "invoices.create")).toBe(false);

    // A note is not required, and neither is a second phone.
    await ui.click(field("نرخ تبادله (افغانی برای ۱ دالر)"));
    await ui.paste("70");
    await ui.click(field("مبلغ دریافت‌شده (دالر)"));
    await ui.paste("1200");
    await ui.click(screen.getAllByRole("button", { name: /ثبت فاکتور/ })[0]);
    await waitFor(() => expect(invoke.mock.calls.some((c) => c[1]?.method === "invoices.create")).toBe(true));
  }, 30_000);

  it("keeps the form open and shows the field error when the core rejects it", async () => {
    const ui = userEvent.setup({ delay: null });
    invoke.mockImplementation(async (_cmd: string, args: any) => {
      if (args?.method === "settings.get") return { free_service_months: "12", free_service_visits: "3" };
      if (args?.method === "invoices.create") {
        throw { code: "VALIDATION", message: "برای این شماره شاسی قبلاً فاکتور صادر شده است", field: "mc_chassis_no" };
      }
      return {};
    });
    renderPage();
    await waitFor(() => expect(invoke).toHaveBeenCalled());

    await fillRequired(ui);
    await ui.click(field("نرخ تبادله (افغانی برای ۱ دالر)"));
    await ui.paste("70");
    await ui.click(field("مبلغ دریافت‌شده (دالر)"));
    await ui.paste("1200");
    await ui.click(screen.getAllByRole("button", { name: /ثبت فاکتور/ })[0]);

    // Shown twice on purpose: as a toast, and under the field it belongs to.
    const shown = await screen.findAllByText("برای این شماره شاسی قبلاً فاکتور صادر شده است");
    expect(shown.length).toBeGreaterThan(0);
    expect(navigate).not.toHaveBeenCalled();
  }, 30_000);
});
