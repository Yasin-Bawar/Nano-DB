import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import React from "react";
import { ToastProvider } from "../components/Toast";
import { AuthContext } from "../context/AuthContext";
import type { Permission, SessionUser } from "../lib/permissions";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const PERMS: Permission[] = ["parts.view", "parts.edit", "stock.view"];
const user: SessionUser = { id: "u1", username: "anbardar", full_name: "انباردار", role: "warehouse", permissions: PERMS };

function wrap(ui: React.ReactNode, path = "/") {
  return render(
    <ToastProvider>
      <AuthContext.Provider
        value={{ user, locked: null, login: vi.fn(), logout: vi.fn(), can: (p) => PERMS.includes(p), refreshUser: vi.fn() }}
      >
        <MemoryRouter initialEntries={[path]}>{ui}</MemoryRouter>
      </AuthContext.Provider>
    </ToastProvider>,
  );
}

/** Answer `rpc` calls with the shapes the Rust core actually returns. */
function core(handlers: Record<string, unknown>) {
  invoke.mockImplementation((_cmd: string, args: any) => {
    const method = args?.method as string;
    if (method in handlers) {
      const h = handlers[method];
      return Promise.resolve(typeof h === "function" ? (h as any)(args.params) : h);
    }
    return Promise.reject({ code: "NOT_FOUND", message: `no handler for ${method}` });
  });
}

const PART = {
  id: "p1",
  code: "PRT-D01-00001",
  sku: "BRK-100",
  name_fa: "لنت ترمز جلو",
  name_en: "Front brake pad",
  barcode: "6901234567890",
  category_id: "c1",
  brand_id: "b1",
  category_name: "ترمز",
  brand_name: "Bosch",
  unit: "piece",
  pack_qty: 1,
  min_stock: 10,
  storage_location: "A-3",
  last_cost: 450,
  on_hand: 4,
  active: true,
  created_at: "2026-12-01T10:00:00.000Z",
};

describe("the parts list", () => {
  it("shows the stock figure and flags a part that is below its minimum", async () => {
    core({
      "categories.list": [{ id: "c1", name_fa: "ترمز", part_count: 1 }],
      "brands.list": [{ id: "b1", name: "Bosch", part_count: 1 }],
      "parts.list": { rows: [PART, { ...PART, id: "p2", name_fa: "تایر", on_hand: 0, min_stock: 0, sku: "TYR-1" }], total: 2 },
    });
    const { default: PartsPage } = await import("../pages/PartsPage");
    wrap(<PartsPage />);

    await waitFor(() => expect(screen.getByText("لنت ترمز جلو")).toBeInTheDocument());
    // Scoped to the table: the filter dropdown carries the same words.
    const table = within(screen.getByRole("table"));
    // 4 on hand against a minimum of 10 reads as low; nothing left reads as out.
    expect(table.getByText("کم")).toBeInTheDocument();
    expect(table.getByText("تمام شده")).toBeInTheDocument();
    // Persian digits, because the whole interface is Dari.
    expect(table.getByText("۴")).toBeInTheDocument();
    expect(screen.getByText("۲ قطعه")).toBeInTheDocument();
  });

  it("treats the search box as a barcode scanner: Enter on a known number opens the part", async () => {
    const lookup = vi.fn().mockResolvedValue({ part: PART, q: "6901234567890" });
    core({
      "categories.list": [],
      "brands.list": [],
      "parts.list": { rows: [], total: 0 },
      "parts.lookup": lookup,
    });
    const { default: PartsPage } = await import("../pages/PartsPage");
    wrap(<PartsPage />);

    const box = await screen.findByPlaceholderText(/نام، کود پرزه، بارکد/);
    // A USB scanner types the digits and presses Enter.
    await userEvent.type(box, "6901234567890{Enter}");
    await waitFor(() => expect(lookup).toHaveBeenCalledWith({ q: "6901234567890" }));
  });
});

describe("the part form", () => {
  it("sends the part as one parts.save call and shows the field error the core returns", async () => {
    const save = vi
      .fn()
      .mockRejectedValueOnce({ code: "VALIDATION", message: "این کود پرزه قبلاً برای قطعه دیگری ثبت شده است", field: "sku" });
    core({ "categories.list": [], "brands.list": [], "parts.save": save });

    const { default: PartForm } = await import("../pages/PartForm");
    const onSaved = vi.fn();
    wrap(<PartForm open part={null} onClose={vi.fn()} onSaved={onSaved} />);

    await userEvent.type(await screen.findByLabelText(/نام قطعه/), "لنت ترمز");
    await userEvent.type(screen.getByLabelText(/کود\/نمبر پرزه/), "BRK-100");
    await userEvent.click(screen.getByRole("button", { name: "ذخیره" }));

    await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
    const row = save.mock.calls[0][0].row;
    expect(row.name_fa).toBe("لنت ترمز");
    expect(row.sku).toBe("BRK-100");
    // An absent barcode travels as null, not "", or every part without one
    // would collide with every other.
    expect(row.barcode).toBeNull();
    expect(row.pack_qty).toBe(1);

    // The form stays open with the message attached to the offending field.
    expect(await screen.findByText("این کود پرزه قبلاً برای قطعه دیگری ثبت شده است")).toBeInTheDocument();
    expect(onSaved).not.toHaveBeenCalled();
  });
});

describe("the part page", () => {
  it("shows where the pieces are and says stock cannot be typed in", async () => {
    core({
      "parts.get": {
        part: PART,
        barcodes: [{ id: "bc1", barcode: "6901234567777", label: "کارتن ۱۲ عددی" }],
        by_location: [
          { location_id: "l1", location_name: "انبار مرکزی", kind: "warehouse", on_hand: 3 },
          { location_id: "l2", location_name: "فروشگاه", kind: "shop", on_hand: 1 },
        ],
        attachments: [],
      },
    });
    const { default: PartDetailPage } = await import("../pages/PartDetailPage");
    wrap(<PartDetailPage />, "/parts/p1");

    await waitFor(() => expect(screen.getByText("لنت ترمز جلو")).toBeInTheDocument());
    expect(screen.getByText(/انبار مرکزی/)).toBeInTheDocument();
    expect(screen.getByText(/فروشگاه/)).toBeInTheDocument();
    expect(screen.getByText("6901234567777")).toBeInTheDocument();
    expect(screen.getByText(/هر تغییر باید یک حرکت ثبت‌شده داشته باشد/)).toBeInTheDocument();
  });
});
