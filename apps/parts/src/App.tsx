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
import PartsPage from "./pages/PartsPage";
import PartDetailPage from "./pages/PartDetailPage";
import CatalogPage from "./pages/CatalogPage";
import StockPage from "./pages/StockPage";
import MovementsPage from "./pages/MovementsPage";
import StockDocPage from "./pages/StockDocPage";
import SuppliersPage from "./pages/SuppliersPage";
import PurchasesPage from "./pages/PurchasesPage";
import PurchaseDetailPage from "./pages/PurchaseDetailPage";
import CountsPage, { CountSheetPage } from "./pages/CountsPage";
import ReportsPage from "./pages/ReportsPage";
import ProductionPage from "./pages/ProductionPage";
import TransfersPage, { TransferDetailPage } from "./pages/TransfersPage";
import PartsSalesPage, { SaleDetailPage } from "./pages/PartsSalesPage";
import CustomersPage from "./pages/CustomersPage";
import CustomerDetailPage from "./pages/CustomerDetailPage";
import SupplierDetailPage from "./pages/SupplierDetailPage";
import PaymentsPage from "./pages/PaymentsPage";
import ExpensesPage from "./pages/ExpensesPage";
import AccountingPage from "./pages/AccountingPage";
import UsersPage from "./pages/UsersPage";
import SyncPage from "./pages/SyncPage";
import SettingsPage from "./pages/SettingsPage";
import AuditPage from "./pages/AuditPage";
import { RequirePermission } from "./layout/RequirePermission";

export interface AppStatus {
  initialized: boolean;
  store_name: string;
  version: string;
  device: { id: string; name: string; code: string; registered: boolean; server_url: string | null };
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
  if (!status) return <div className="grid h-full place-items-center"><Spinner label="در حال آماده‌سازی NANO Parts..." /></div>;
  if (!status.initialized) return <SetupPage onDone={load} />;
  if (!user) return <LoginPage status={status} />;

  return (
    <Routes>
      <Route element={<AppLayout status={status} />}>
        {/* The store keeper lands on the dashboard: unlike writing an invoice,
            no single warehouse task dominates the day. */}
        <Route index element={<DashboardPage />} />
        {/* Two views of one catalog: what the workers build with, and what the
            shop sells or repairs with. A part marked «both» shows on either. */}
        <Route
          path="parts"
          element={
            <RequirePermission p="parts.view">
              <PartsPage
                purpose="shop"
                title="قطعات فروشگاه"
                blurb="پرزه‌هایی که به مشتری فروخته یا در ترمیم استفاده می‌شود"
              />
            </RequirePermission>
          }
        />
        <Route
          path="assembly-parts"
          element={
            <RequirePermission p="parts.view">
              <PartsPage
                purpose="assembly"
                title="قطعات مونتاژ"
                blurb="پرزه‌هایی که برای ساختن موترسایکل مصرف می‌شود"
              />
            </RequirePermission>
          }
        />
        <Route
          path="motorcycles"
          element={
            <RequirePermission p="parts.view">
              <PartsPage
                itemKind="motorcycle"
                title="موترسایکل‌ها"
                blurb="مدل‌هایی که در گدام مونتاژ ساخته می‌شود"
              />
            </RequirePermission>
          }
        />
        <Route path="parts/:id" element={<RequirePermission p="parts.view"><PartDetailPage /></RequirePermission>} />
        <Route path="production" element={<RequirePermission p="stock.view"><ProductionPage /></RequirePermission>} />
        <Route path="transfers" element={<RequirePermission p="stock.view"><TransfersPage /></RequirePermission>} />
        <Route path="transfers/:id" element={<RequirePermission p="stock.view"><TransferDetailPage /></RequirePermission>} />
        <Route path="sales" element={<RequirePermission p="parts_sales.view"><PartsSalesPage /></RequirePermission>} />
        <Route path="sales/:id" element={<RequirePermission p="parts_sales.view"><SaleDetailPage /></RequirePermission>} />
        <Route path="catalog" element={<RequirePermission p="parts.view"><CatalogPage /></RequirePermission>} />
        <Route path="stock" element={<RequirePermission p="stock.view"><StockPage /></RequirePermission>} />
        <Route path="movements" element={<RequirePermission p="stock.view"><MovementsPage /></RequirePermission>} />
        <Route path="movements/:id" element={<RequirePermission p="stock.view"><StockDocPage /></RequirePermission>} />
        <Route path="customers" element={<RequirePermission p="customers.view"><CustomersPage /></RequirePermission>} />
        <Route path="customers/:id" element={<RequirePermission p="customers.view"><CustomerDetailPage /></RequirePermission>} />
        <Route path="payments" element={<RequirePermission p="payments.view"><PaymentsPage /></RequirePermission>} />
        <Route path="expenses" element={<RequirePermission p="expenses.view"><ExpensesPage /></RequirePermission>} />
        <Route path="accounting" element={<RequirePermission p="accounting.view"><AccountingPage /></RequirePermission>} />
        <Route path="users" element={<RequirePermission p="users.manage"><UsersPage /></RequirePermission>} />
        <Route path="suppliers" element={<RequirePermission p="purchasing.view"><SuppliersPage /></RequirePermission>} />
        <Route path="suppliers/:id" element={<RequirePermission p="purchasing.view"><SupplierDetailPage /></RequirePermission>} />
        <Route path="purchases" element={<RequirePermission p="purchasing.view"><PurchasesPage /></RequirePermission>} />
        <Route path="purchases/:id" element={<RequirePermission p="purchasing.view"><PurchaseDetailPage /></RequirePermission>} />
        <Route path="counts" element={<RequirePermission p="stock.count"><CountsPage /></RequirePermission>} />
        <Route path="counts/:id" element={<RequirePermission p="stock.count"><CountSheetPage /></RequirePermission>} />
        <Route path="reports" element={<RequirePermission p="stock_reports.view"><ReportsPage /></RequirePermission>} />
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
