import { describe, expect, it } from "vitest";
import { can, PERMISSION_GROUPS, PERMISSION_LABELS, type SessionUser } from "../lib/permissions";

const user = (permissions: SessionUser["permissions"]): SessionUser => ({ id: "1", username: "u", full_name: "U", role: "sales", permissions });

describe("permissions", () => {
  it("checks the permissions sent by the core", () => {
    const seller = user(["sales.view", "sales.create"]);
    expect(can(seller, "sales.create")).toBe(true);
    expect(can(seller, "sales.void")).toBe(false);
    expect(can(null, "sales.view")).toBe(false);
  });

  it("every permission has a Dari label and belongs to exactly one group", () => {
    const grouped = PERMISSION_GROUPS.flatMap((g) => g.items);
    expect(new Set(grouped).size).toBe(grouped.length);
    expect(grouped.sort()).toEqual(Object.keys(PERMISSION_LABELS).sort());
  });
});
