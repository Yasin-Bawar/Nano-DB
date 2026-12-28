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

const PERMS: Permission[] = ["parts.view", "parts.edit", "stock.view", "stock.move", "stock.count", "purchasing.view"];
const user: SessionUser = { id: "u1", username: "anbardar", full_name: "انباردار", role: "warehouse", permissions: PERMS };

/** The store keeper by default; pass `OWNER` for the person who approves. */
function wrap(ui: React.ReactNode, path = "/", perms: Permission[] = PERMS) {
  const who: SessionUser = { ...user, permissions: perms };
  return render(
    <ToastProvider>
      <AuthContext.Provider
        value={{ user: who, locked: null, login: vi.fn(), logout: vi.fn(), can: (p) => perms.includes(p), refreshUser: vi.fn() }}
      >
        <MemoryRouter initialEntries={[path]}>{ui}</MemoryRouter>
      </AuthContext.Provider>
    </ToastProvider>,
  );
}

/** The owner: he may approve, which the store keeper deliberately may not. */
const OWNER: Permission[] = [...PERMS, "stock.approve"];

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

const PAD = { id: "p1", sku: "BRK-100", name_fa: "لنت ترمز", unit: "piece", on_hand: 80, storage_location: "A-3" };

describe("sending parts to the shop", () => {
  it("raises a request naming the worker, and says nothing has moved yet", async () => {
    const create = vi.fn().mockResolvedValue({ id: "r1", doc_no: "REQ-D01-00001", status: "pending" });
    core({
      // The names typed on earlier dispatches, offered back so one worker does
      // not become three spellings.
      "stock.workers": [{ name: "احمد", dispatch_count: 4 }],
      "parts.list": { rows: [PAD], total: 1 },
      "parts.lookup": { part: null },
      "transfers.list": { rows: [], total: 0, pending: 0 },
      "transfers.create": create,
    });
    const { default: TransfersPage } = await import("../pages/TransfersPage");
    wrap(<TransfersPage />);

    await userEvent.click(await screen.findByRole("button", { name: /درخواست جدید/ }));

    // The field offers names used before — covered in `worker-input.test.tsx`;
    // here the point is what the finished request sends.
    const nameBox = await screen.findByPlaceholderText(/نام کارگری که جنس را می‌برد/);
    // The names come from `stock.workers`, fetched once when the field mounts,
    // so wait for the list rather than racing it: focusing offers every known
    // name, and seeing one proves the fetch has landed.
    //
    // Then pick the name instead of typing it. That is what a clerk does --
    // picking is the whole point of the field, so one worker does not become
    // three spellings -- and it is the only part of this interaction that can
    // fail in a way this test is here to catch. Typing it and looking the
    // suggestion up again proved nothing the filtering test does not already
    // prove deterministically, and it was the line that failed on a loaded
    // runner twice.
    await userEvent.click(nameBox);
    await userEvent.click(await screen.findByRole("button", { name: /احمد/ }));
    expect(nameBox).toHaveValue("احمد");

    await userEvent.type(screen.getByPlaceholderText(/پرزه یا موترسایکل/), "لنت");
    await userEvent.click(await screen.findByRole("button", { name: /لنت ترمز/ }));

    // The form says plainly that asking is not moving.
    expect(screen.getByText(/هیچ جنسی جابه‌جا نمی‌شود/)).toBeInTheDocument();

    // Clicking into the quantity selects what is there, so typing replaces it
    // rather than appending — a clerk changing 1 to 20 must not get 120.
    const qty = screen.getAllByRole("textbox").find((i) => (i as HTMLInputElement).value === "1")!;
    await userEvent.type(qty, "20");
    await userEvent.click(screen.getByRole("button", { name: "ثبت درخواست" }));

    await waitFor(() => expect(create).toHaveBeenCalledTimes(1));
    const sent = create.mock.calls[0][0];
    expect(sent.worker_name).toBe("احمد");
    expect(sent.lines).toEqual([{ part_id: "p1", qty: 20 }]);
  });

  it("will not let a request be raised without a worker's name", async () => {
    core({
      "stock.workers": [],
      "parts.list": { rows: [PAD], total: 1 },
      "parts.lookup": { part: null },
      "transfers.list": { rows: [], total: 0, pending: 0 },
    });
    const { default: TransfersPage } = await import("../pages/TransfersPage");
    wrap(<TransfersPage />);

    await userEvent.click(await screen.findByRole("button", { name: /درخواست جدید/ }));
    await userEvent.type(await screen.findByPlaceholderText(/پرزه یا موترسایکل/), "لنت");
    await userEvent.click(await screen.findByRole("button", { name: /لنت ترمز/ }));

    // Something is on the sheet but nobody is named, so the button stays shut.
    expect(screen.getByRole("button", { name: "ثبت درخواست" })).toBeDisabled();
  });

  it("offers approve and reject to the owner, and the move only afterwards", async () => {
    const approve = vi.fn().mockResolvedValue({ status: "approved" });
    core({
      "transfers.get": {
        request: {
          id: "r1", doc_no: "REQ-D01-00001", request_date: "2026-12-02", worker_name: "احمد",
          status: "pending", from_name: "انبار مرکزی", to_name: "فروشگاه", note: null,
        },
        lines: [
          { id: "i1", part_id: "p1", qty: 20, part_name: "لنت ترمز", sku: "BRK-100", unit: "piece", available: 80 },
        ],
      },
      "transfers.approve": approve,
    });
    const { TransferDetailPage } = await import("../pages/TransfersPage");
    wrap(<TransferDetailPage />, "/transfers/r1", OWNER);

    await waitFor(() => expect(screen.getByText("احمد")).toBeInTheDocument());
    // While it waits, the owner decides — and there is no "send" button yet.
    expect(screen.getByRole("button", { name: "تأیید" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "رد" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /ارسال کن/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "تأیید" }));
    // The confirmation says approval is permission, not the movement.
    expect(await screen.findByText(/جنس در همین لحظه جابه‌جا نمی‌شود/)).toBeInTheDocument();
  });

  it("does not offer approval to the person who asked for it", async () => {
    core({
      "transfers.get": {
        request: {
          id: "r1", doc_no: "REQ-D01-00001", request_date: "2026-12-02", worker_name: "احمد",
          status: "pending", from_name: "انبار مرکزی", to_name: "فروشگاه", note: null,
        },
        lines: [{ id: "i1", part_id: "p1", qty: 20, part_name: "لنت ترمز", sku: "BRK-100", unit: "piece", available: 80 }],
      },
    });
    const { TransferDetailPage } = await import("../pages/TransfersPage");
    wrap(<TransferDetailPage />, "/transfers/r1");

    await waitFor(() => expect(screen.getByText("احمد")).toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "تأیید" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "رد" })).not.toBeInTheDocument();
    // He can withdraw his own request, which is not the same as approving it.
    expect(screen.getByRole("button", { name: /لغو درخواست/ })).toBeInTheDocument();
  });

  it("asks for a reason before correcting stock", async () => {
    core({
      "suppliers.list": [],
      "stock.workers": [],
      "parts.list": { rows: [PAD], total: 1 },
      "parts.lookup": { part: null },
      "stock.adjust": vi.fn().mockResolvedValue({ doc: { id: "d2", doc_no: "ADJ-D01-00001" } }),
    });
    const { default: StockDocForm } = await import("../pages/StockDocForm");
    wrap(<StockDocForm kind="adjustment" open onClose={vi.fn()} onSaved={vi.fn()} />);

    // The reason field is marked required, and the form explains that a
    // negative quantity reduces stock.
    expect(await screen.findByText(/چرا موجودی تغییر می‌کند/)).toBeInTheDocument();
    expect(screen.getByText(/موجودی هیچ‌وقت منفی نمی‌شود/)).toBeInTheDocument();
  });
});

describe("the movements page", () => {
  it("shows each ledger row with the direction it moved stock", async () => {
    core({
      "stock.docs": { rows: [], total: 0 },
      "stock.movements": {
        rows: [
          {
            id: "m1", doc_id: "d1", doc_no: "DSP-D01-00001", kind: "dispatch", doc_date: "2026-12-01",
            worker_name: "احمد", part_name: "لنت ترمز", sku: "BRK-100", unit: "piece",
            location_name: "انبار مرکزی", qty_delta: -20,
          },
          {
            id: "m2", doc_id: "d1", doc_no: "DSP-D01-00001", kind: "dispatch", doc_date: "2026-12-01",
            worker_name: "احمد", part_name: "لنت ترمز", sku: "BRK-100", unit: "piece",
            location_name: "فروشگاه", qty_delta: 20,
          },
        ],
        total: 2,
      },
    });
    const { default: MovementsPage } = await import("../pages/MovementsPage");
    wrap(<MovementsPage />);

    // Switch from the document list to the ledger.
    await userEvent.click(await screen.findByRole("tab", { name: /دفتر انبار/ }));

    await waitFor(() => expect(screen.getAllByText("احمد").length).toBeGreaterThan(0));
    const table = within(screen.getByRole("table"));
    // One move, two rows: out of the store house and into the shop.
    expect(table.getByText(/−۲۰/)).toBeInTheDocument();
    expect(table.getByText(/\+۲۰/)).toBeInTheDocument();
    expect(table.getByText("انبار مرکزی")).toBeInTheDocument();
    expect(table.getByText("فروشگاه")).toBeInTheDocument();
  });
});
