import { describe, expect, it } from "vitest";
import { can, PERMISSION_GROUPS, PERMISSION_LABELS, type SessionUser } from "../lib/permissions";

const user = (permissions: SessionUser["permissions"]): SessionUser => ({
  id: "1",
  username: "u",
  full_name: "U",
  role: "warehouse",
  permissions,
});

describe("permissions", () => {
  it("checks the permissions sent by the core", () => {
    const keeper = user(["stock.view", "stock.move"]);
    expect(can(keeper, "stock.move")).toBe(true);
    expect(can(keeper, "stock.count")).toBe(false);
    expect(can(null, "stock.view")).toBe(false);
  });

  it("every permission has a Dari label and belongs to exactly one group", () => {
    const grouped = PERMISSION_GROUPS.flatMap((g) => g.items);
    expect(new Set(grouped).size).toBe(grouped.length);
    expect(grouped.sort()).toEqual(Object.keys(PERMISSION_LABELS).sort());
  });

  it("does not offer the sales application's permissions", () => {
    const names = Object.keys(PERMISSION_LABELS);
    // Motorcycle invoicing, tune-up visits and the repair benches belong to
    // NANO Sales and have no screen here. `customers.*` and `users.manage` are
    // deliberately absent from this list: they are shared, because the parts
    // counter sells to the same people and this application has its own
    // accounts to manage.
    for (const sales of [
      "sales.create",
      "sales.view",
      "sales.void",
      "service.view",
      "service.edit",
      "reports.view",
      "repairs.view",
      "repairs.edit",
      "repairs.fix",
    ]) {
      expect(names).not.toContain(sales);
    }
  });

  /** The counter clerk is the limited account the brief asks for. */
  it("keeps the margins and the warehouse away from a counter clerk", () => {
    const clerk: SessionUser = {
      id: "u1",
      username: "counter",
      full_name: "فروشنده",
      role: "counter",
      permissions: ["parts.view", "stock.view", "parts_sales.view", "parts_sales.create", "customers.view"],
    };
    expect(can(clerk, "parts_sales.create")).toBe(true);
    for (const withheld of ["accounting.view", "stock.move", "stock.approve", "purchasing.edit"] as const) {
      expect(can(clerk, withheld)).toBe(false);
    }
  });
});
