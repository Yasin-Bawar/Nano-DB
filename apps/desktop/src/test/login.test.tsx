import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

import { AuthProvider, useAuth } from "../context/AuthContext";
import LoginPage from "../pages/LoginPage";
import { ToastProvider } from "../components/Toast";
import { rpc } from "../lib/api";

const status = { initialized: true, store_name: "NANO", version: "1.0.0", schema_version: 1, device: { code: "D01", registered: false, server_url: null, name: "PC" } } as any;

function WhoAmI() {
  const { user } = useAuth();
  return <div>{user ? `user:${user.username}` : <LoginPage status={status} />}</div>;
}

const renderApp = () => render(<ToastProvider><AuthProvider><WhoAmI /></AuthProvider></ToastProvider>);

describe("login", () => {
  beforeEach(() => invoke.mockReset());

  it("logs in through the rpc command and keeps the token for later calls", async () => {
    invoke.mockImplementation(async (_cmd: string, args: any) => {
      if (args?.method === "auth.login") return { token: "tok-1", user: { id: "u1", username: "admin", full_name: "مدیر", role: "admin", permissions: ["sales.view"] } };
      return {};
    });
    renderApp();
    const [user, pass] = screen.getAllByRole("textbox").concat(Array.from(document.querySelectorAll("input[type=password]")) as HTMLElement[]);
    await userEvent.type(user, "admin");
    await userEvent.type(pass, "secret123");
    await userEvent.keyboard("{Enter}");
    await screen.findByText("user:admin");
    expect(invoke).toHaveBeenCalledWith("rpc", { token: null, method: "auth.login", params: { username: "admin", password: "secret123" } });
    await rpc("customers.list");
    expect(invoke).toHaveBeenLastCalledWith("rpc", { token: "tok-1", method: "customers.list", params: {} });
  });

  it("shows the Dari error from the core and clears the password", async () => {
    invoke.mockImplementation(async (_cmd: string, args: any) => {
      if (args?.method === "auth.login") throw { code: "INVALID_CREDENTIALS", message: "نام کاربری یا رمز عبور اشتباه است" };
      return {};
    });
    renderApp();
    const user = screen.getAllByRole("textbox")[0];
    const pass = document.querySelector("input[type=password]") as HTMLInputElement;
    await userEvent.type(user, "admin");
    await userEvent.type(pass, "wrong");
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText("نام کاربری یا رمز عبور اشتباه است")).toBeInTheDocument();
    await waitFor(() => expect(pass.value).toBe(""));
  });
});
