import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import React from "react";
import { WorkerInput } from "../components/inputs";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

function Harness() {
  const [v, setV] = React.useState("");
  return (
    <div>
      <WorkerInput value={v} onChange={setV} />
      <output data-testid="chosen">{v}</output>
    </div>
  );
}

/**
 * The men who collect parts have no accounts, so their names are typed. One
 * worker becoming three spellings would fragment the per-worker report, which
 * is the report the owner actually reads — so picking a name used before has
 * to work reliably.
 */
describe("the worker name box", () => {
  it("offers the names used before and picking one fills the field", async () => {
    invoke.mockImplementation((_c: string, args: any) =>
      args?.method === "stock.workers"
        ? Promise.resolve([
            { name: "احمد", dispatch_count: 4 },
            { name: "محمود", dispatch_count: 1 },
          ])
        : Promise.reject({ code: "NOT_FOUND", message: "x" }),
    );
    render(<Harness />);

    const box = screen.getByPlaceholderText(/نام کارگری/);
    // The names arrive from `stock.workers` after the field mounts, so wait
    // for them rather than typing into an empty list and hoping the fetch
    // lands inside the assertion's window. Focusing offers every name.
    await userEvent.click(box);
    await screen.findByRole("button", { name: /محمود/ });

    await userEvent.type(box, "اح");

    // Only the matching name is offered, with how often he has collected.
    const suggestion = await screen.findByRole("button", { name: /احمد/ });
    expect(screen.queryByRole("button", { name: /محمود/ })).not.toBeInTheDocument();
    expect(suggestion).toHaveTextContent("۴ بار");

    // Clicking it must not be lost to the field blurring first.
    await userEvent.click(suggestion);
    await waitFor(() => expect(screen.getByTestId("chosen")).toHaveTextContent("احمد"));
    expect(box).toHaveValue("احمد");
  });

  it("still allows a name nobody has used before", async () => {
    invoke.mockImplementation(() => Promise.resolve([]));
    render(<Harness />);
    await userEvent.type(screen.getByPlaceholderText(/نام کارگری/), "کارگر تازه");
    expect(screen.getByTestId("chosen")).toHaveTextContent("کارگر تازه");
  });
});
