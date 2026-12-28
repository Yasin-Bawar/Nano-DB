import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { DataTable } from "../components/DataTable";
import { ConfirmDialog } from "../components/Modal";
import { DateInput, MoneyInput } from "../components/inputs";
import { useState } from "react";

const rows = [
  { id: "a", name: "سیکل برقی", price: 300 },
  { id: "b", name: "باتری", price: 100 },
  { id: "c", name: "چارجر", price: 200 },
];

describe("DataTable", () => {
  it("sorts by a column and opens rows with the keyboard", async () => {
    const onRowClick = vi.fn();
    render(<DataTable rows={rows} onRowClick={onRowClick} columns={[{ key: "name", header: "نام" }, { key: "price", header: "قیمت" }]} />);
    fireEvent.click(screen.getByText("قیمت"));
    const cells = screen.getAllByRole("row").slice(1).map((r) => r.textContent);
    expect(cells).toEqual(["باتری100", "چارجر200", "سیکل برقی300"]);
    const table = screen.getByRole("table");
    fireEvent.keyDown(table, { key: "ArrowDown" });
    fireEvent.keyDown(table, { key: "ArrowDown" });
    fireEvent.keyDown(table, { key: "Enter" });
    expect(onRowClick).toHaveBeenCalledWith(rows[2]);
  });

  it("shows the empty message", () => {
    render(<DataTable rows={[]} columns={[{ key: "name", header: "نام" }]} empty="خالی" />);
    expect(screen.getByText("خالی")).toBeInTheDocument();
  });
});

describe("ConfirmDialog", () => {
  it("requires a reason before confirming", async () => {
    const onConfirm = vi.fn();
    render(<ConfirmDialog open title="ابطال فاکتور" message="مطمئن هستید؟" confirmLabel="ابطال" requireReason danger onConfirm={onConfirm} onClose={() => {}} />);
    const button = screen.getByRole("button", { name: "ابطال" });
    expect(button).toBeDisabled();
    await userEvent.type(screen.getByRole("textbox"), "اشتباه در ثبت");
    expect(button).toBeEnabled();
    await userEvent.click(button);
    expect(onConfirm).toHaveBeenCalledWith("اشتباه در ثبت");
  });
});

describe("inputs", () => {
  it("DateInput stores the Gregorian date for the chosen Solar Hijri day", async () => {
    const onChange = vi.fn();
    render(<DateInput value="2026-03-21" onChange={onChange} />);
    await userEvent.selectOptions(screen.getByLabelText("ماه"), "2"); // ثور
    expect(onChange).toHaveBeenLastCalledWith("2026-04-21");
  });

  it("MoneyInput accepts Persian digits", async () => {
    function Harness() {
      const [v, setV] = useState<number | null>(null);
      return <><MoneyInput value={v} onChange={setV} /><output>{String(v)}</output></>;
    }
    render(<Harness />);
    await userEvent.type(screen.getByRole("textbox"), "۲۵۰۰۰");
    expect(screen.getByRole("status")).toHaveTextContent("25000");
  });
});
