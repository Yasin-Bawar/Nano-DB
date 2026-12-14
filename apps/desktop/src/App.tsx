import { useCallback, useEffect, useState } from "react";
import { HashRouter, Navigate, Route, Routes } from "react-router-dom";
import { AuthProvider, useAuth } from "./context/AuthContext";
import { ToastProvider } from "./components/Toast";
import { UpdatePrompt } from "./components/UpdatePrompt";
import { Spinner } from "./components/ui";
import { errorMessage, rpc } from "./lib/api";
import AppLayout from "./layout/AppLayout";
import LoginPage from "./pages/LoginPage";
import SetupPage from "./pages/SetupPage";
import BootErrorPage from "./pages/BootErrorPage";
import DashboardPage from "./pages/DashboardPage";
import NewInvoicePage from "./pages/NewInvoicePage";
import InvoicesPage from "./pages/InvoicesPage";
import InvoiceDetailPage from "./pages/InvoiceDetailPage";
import CustomersPage from "./pages/CustomersPage";
import RepairsPage from "./pages/RepairsPage";
import RepairDetailPage from "./pages/RepairDetailPage";
import CustomerDetailPage from "./pages/CustomerDetailPage";
import ReportsPage from "./pages/ReportsPage";
import EmployeesPage from "./pages/EmployeesPage";
import SyncPage from "./pages/SyncPage";
import SettingsPage from "./pages/SettingsPage";
import AuditPage from "./pages/AuditPage";
import { RequirePermission } from "./layout/RequirePermission";

export interface AppStatus {
  initialized: boolean;
  store_name: string;
  version: string;
  device: { id: string; name: string; code: string; registered: boolean; server_url: string | null ; server_built_in?: boolean };
}

/**
 * Writing a factor is what the application is for, so it is the landing page
 * rather than a dashboard. A technician cannot write one, so he starts on the
 * list he does use instead of a permission-denied screen.
 */
function Home() {
  const { user, can } = useAuth();
  if (can("sales.create")) return <NewInvoicePage />;
  // A repair bench starts on its own list rather than on a sales page.
  if (user?.role === "battery_tech") return <Navigate to="/repairs/battery" replace />;
  if (user?.role === "motorcycle_tech") return <Navigate to="/repairs/motorcycle" replace />;
  if (can("repairs.view") && !can("sales.view")) return <Navigate to="/repairs/motorcycle" replace />;
  if (can("sales.view")) return <Navigate to="/invoices" replace />;
  return <DashboardPage />;
}

function Shell() {
  const { user } = useAuth();
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [bootError, setBootError] = useState<{ code: string; message: string } | null>(null);

  const load = useCallback(async () => {
    try {
      setStatus(await rpc<AppStatus>("app.status"));
      setBootError(null);
    } catch (e: any) {
      setBootError({ code: e?.code ?? "INTERNAL", message: errorMessage(e) });
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  if (bootError) return <BootErrorPage error={bootError} onRetry={load} />;
  if (!status) return <div className="grid h-full place-items-center"><Spinner label="در حال آماده‌سازی NANO..." /></div>;
  if (!status.initialized) return <SetupPage onDone={load} />;
  if (!user) return <LoginPage status={status} />;

  return (
    <Routes>
      <Route element={<AppLayout status={status} />}>
        <Route index element={<Home />} />
        <Route path="invoices" element={<RequirePermission p="sales.view"><InvoicesPage /></RequirePermission>} />
        <Route path="invoices/:id" element={<RequirePermission p="sales.view"><InvoiceDetailPage /></RequirePermission>} />
        <Route path="customers" element={<RequirePermission p="customers.view"><CustomersPage /></RequirePermission>} />
        <Route path="repairs/battery" element={<RequirePermission p="repairs.view"><RepairsPage kind="battery" /></RequirePermission>} />
        <Route path="repairs/motorcycle" element={<RequirePermission p="repairs.view"><RepairsPage kind="motorcycle" /></RequirePermission>} />
        <Route path="repairs/:id" element={<RequirePermission p="repairs.view"><RepairDetailPage /></RequirePermission>} />
        <Route path="customers/:id" element={<RequirePermission p="customers.view"><CustomerDetailPage /></RequirePermission>} />
        <Route path="dashboard" element={<DashboardPage />} />
        <Route path="reports" element={<RequirePermission p="reports.view"><ReportsPage /></RequirePermission>} />
        <Route path="employees" element={<RequirePermission p="users.manage"><EmployeesPage /></RequirePermission>} />
        <Route path="sync" element={<SyncPage />} />
        <Route path="settings" element={<SettingsPage onStatusChange={load} />} />
        <Route path="audit" element={<RequirePermission p="audit.view"><AuditPage /></RequirePermission>} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <AuthProvider>
        <HashRouter>
          <Shell />
        </HashRouter>
        {/* Outside the router and outside the login gate: a required update
            applies to whoever opens the application, signed in or not. */}
        <UpdatePrompt />
      </AuthProvider>
    </ToastProvider>
  );
}
