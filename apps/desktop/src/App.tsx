import { useCallback, useEffect, useState } from "react";
import { HashRouter, Navigate, Route, Routes } from "react-router-dom";
import { AuthProvider, useAuth } from "./context/AuthContext";
import { ToastProvider } from "./components/Toast";
import { Spinner } from "./components/ui";
import { errorMessage, rpc } from "./lib/api";
import AppLayout from "./layout/AppLayout";
import LoginPage from "./pages/LoginPage";
import SetupPage from "./pages/SetupPage";
import BootErrorPage from "./pages/BootErrorPage";
import DashboardPage from "./pages/DashboardPage";
import CustomersPage from "./pages/CustomersPage";
import CustomerDetailPage from "./pages/CustomerDetailPage";
import BicyclesPage from "./pages/BicyclesPage";
import BatteriesPage from "./pages/BatteriesPage";
import ProductsPage from "./pages/ProductsPage";
import SalesPage from "./pages/SalesPage";
import NewSalePage from "./pages/NewSalePage";
import SaleDetailPage from "./pages/SaleDetailPage";
import PaymentsPage from "./pages/PaymentsPage";
import WarrantiesPage from "./pages/WarrantiesPage";
import WarrantyDetailPage from "./pages/WarrantyDetailPage";
import ServicePage from "./pages/ServicePage";
import ServiceDetailPage from "./pages/ServiceDetailPage";
import ReportsPage from "./pages/ReportsPage";
import EmployeesPage from "./pages/EmployeesPage";
import SyncPage from "./pages/SyncPage";
import SettingsPage from "./pages/SettingsPage";
import AuditPage from "./pages/AuditPage";
import { RequirePermission } from "./layout/RequirePermission";
import type { ServerInfo } from "./components/ServerSettings";

export interface AppStatus {
  initialized: boolean;
  store_name: string;
  version: string;
  device: { id: string; name: string; code: string; registered: boolean; server_url: string | null };
  server?: ServerInfo;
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
  if (!status.initialized) return <SetupPage server={status.server} onDone={load} />;
  if (!user) return <LoginPage status={status} />;

  return (
    <Routes>
      <Route element={<AppLayout status={status} />}>
        <Route index element={<DashboardPage />} />
        <Route path="customers" element={<RequirePermission p="customers.view"><CustomersPage /></RequirePermission>} />
        <Route path="customers/:id" element={<RequirePermission p="customers.view"><CustomerDetailPage /></RequirePermission>} />
        <Route path="bicycles" element={<RequirePermission p="inventory.view"><BicyclesPage /></RequirePermission>} />
        <Route path="batteries" element={<RequirePermission p="inventory.view"><BatteriesPage /></RequirePermission>} />
        <Route path="products" element={<RequirePermission p="inventory.view"><ProductsPage /></RequirePermission>} />
        <Route path="sales" element={<RequirePermission p="sales.view"><SalesPage /></RequirePermission>} />
        <Route path="sales/new" element={<RequirePermission p="sales.create"><NewSalePage /></RequirePermission>} />
        <Route path="sales/:id" element={<RequirePermission p="sales.view"><SaleDetailPage /></RequirePermission>} />
        <Route path="payments" element={<RequirePermission p="payments.view"><PaymentsPage /></RequirePermission>} />
        <Route path="warranties" element={<RequirePermission p="warranties.view"><WarrantiesPage /></RequirePermission>} />
        <Route path="warranties/:id" element={<RequirePermission p="warranties.view"><WarrantyDetailPage /></RequirePermission>} />
        <Route path="service" element={<RequirePermission p="service.view"><ServicePage /></RequirePermission>} />
        <Route path="service/:id" element={<RequirePermission p="service.view"><ServiceDetailPage /></RequirePermission>} />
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
      </AuthProvider>
    </ToastProvider>
  );
}
