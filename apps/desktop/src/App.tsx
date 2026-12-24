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
// The warehouse half. `StockReportsPage` and `StockDashboardPage` are the
// parts application's reports and dashboard: they keep their own routes rather
// than being folded into the sales ones, because they answer different
// questions and both are wanted.
import PartsPage from "./pages/PartsPage";
import PartDetailPage from "./pages/PartDetailPage";
import CatalogPage from "./pages/CatalogPage";
import StockPage from "./pages/StockPage";
import MovementsPage from "./pages/MovementsPage";
import StockDocPage from "./pages/StockDocPage";
import SuppliersPage from "./pages/SuppliersPage";
import SupplierDetailPage from "./pages/SupplierDetailPage";
import PurchasesPage from "./pages/PurchasesPage";
import PurchaseDetailPage from "./pages/PurchaseDetailPage";
import CountsPage, { CountSheetPage } from "./pages/CountsPage";
import ProductionPage from "./pages/ProductionPage";
import TransfersPage, { TransferDetailPage } from "./pages/TransfersPage";
import PartsSalesPage, { SaleDetailPage } from "./pages/PartsSalesPage";
import PaymentsPage from "./pages/PaymentsPage";
import ExpensesPage from "./pages/ExpensesPage";
import AccountingPage from "./pages/AccountingPage";
import StockReportsPage from "./pages/StockReportsPage";
import StockDashboardPage from "./pages/StockDashboardPage";
import { RequirePermission } from "./layout/RequirePermission";

export interface AppStatus {
  initialized: boolean;
  /** Whether this build carries the address of the one shop. */
  online_built_in?: boolean;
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
  // Only the very first computer of a shop creates one. Asking for the form
  // is deliberate, never the default.
  const [makingStore, setMakingStore] = useState(false);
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
  // There is one shop, so a computer that knows where it is has nothing to
  // decide: it signs in, and signing in is also how it joins. The setup form
  // is for the computer that creates the shop in the first place, and for a
  // development build that carries no address.
  if ((!status.initialized && !status.online_built_in) || makingStore) return <SetupPage onDone={load} />;
  if (!user) return <LoginPage status={status} onJoined={load} onNewStore={() => setMakingStore(true)} />;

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
        <Route path="users" element={<RequirePermission p="users.manage"><EmployeesPage /></RequirePermission>} />
        <Route path="employees" element={<Navigate to="/users" replace />} />
        <Route path="sync" element={<SyncPage />} />
        <Route path="settings" element={<SettingsPage onStatusChange={load} />} />
        <Route path="audit" element={<RequirePermission p="audit.view"><AuditPage /></RequirePermission>} />

        {/* The warehouse. Two views of one catalog: what the workers build
            with, and what the shop sells or repairs with. A part marked
            «both» shows on either. */}
        <Route
          path="parts"
          element={
            <RequirePermission p="parts.view">
              <PartsPage purpose="shop" title="قطعات فروشگاه" blurb="پرزه‌هایی که به مشتری فروخته یا در ترمیم استفاده می‌شود" />
            </RequirePermission>
          }
        />
        <Route
          path="assembly-parts"
          element={
            <RequirePermission p="parts.view">
              <PartsPage purpose="assembly" title="قطعات مونتاژ" blurb="پرزه‌هایی که برای ساختن موترسایکل مصرف می‌شود" />
            </RequirePermission>
          }
        />
        <Route
          path="motorcycles"
          element={
            <RequirePermission p="parts.view">
              <PartsPage itemKind="motorcycle" title="موترسایکل‌ها" blurb="مدل‌هایی که در گدام مونتاژ ساخته می‌شود" />
            </RequirePermission>
          }
        />
        <Route path="parts/:id" element={<RequirePermission p="parts.view"><PartDetailPage /></RequirePermission>} />
        <Route path="catalog" element={<RequirePermission p="parts.view"><CatalogPage /></RequirePermission>} />
        <Route path="stock" element={<RequirePermission p="stock.view"><StockPage /></RequirePermission>} />
        <Route path="movements" element={<RequirePermission p="stock.view"><MovementsPage /></RequirePermission>} />
        <Route path="movements/:id" element={<RequirePermission p="stock.view"><StockDocPage /></RequirePermission>} />
        <Route path="production" element={<RequirePermission p="stock.view"><ProductionPage /></RequirePermission>} />
        <Route path="transfers" element={<RequirePermission p="stock.view"><TransfersPage /></RequirePermission>} />
        <Route path="transfers/:id" element={<RequirePermission p="stock.view"><TransferDetailPage /></RequirePermission>} />
        <Route path="counts" element={<RequirePermission p="stock.count"><CountsPage /></RequirePermission>} />
        <Route path="counts/:id" element={<RequirePermission p="stock.count"><CountSheetPage /></RequirePermission>} />

        {/* Counter sales of parts. `/invoices` is a motorcycle factor; this is
            the parts counter, and the two are different documents. */}
        <Route path="parts-sales" element={<RequirePermission p="parts_sales.view"><PartsSalesPage /></RequirePermission>} />
        <Route path="parts-sales/:id" element={<RequirePermission p="parts_sales.view"><SaleDetailPage /></RequirePermission>} />

        <Route path="suppliers" element={<RequirePermission p="purchasing.view"><SuppliersPage /></RequirePermission>} />
        <Route path="suppliers/:id" element={<RequirePermission p="purchasing.view"><SupplierDetailPage /></RequirePermission>} />
        <Route path="purchases" element={<RequirePermission p="purchasing.view"><PurchasesPage /></RequirePermission>} />
        <Route path="purchases/:id" element={<RequirePermission p="purchasing.view"><PurchaseDetailPage /></RequirePermission>} />

        <Route path="payments" element={<RequirePermission p="payments.view"><PaymentsPage /></RequirePermission>} />
        <Route path="expenses" element={<RequirePermission p="expenses.view"><ExpensesPage /></RequirePermission>} />
        <Route path="accounting" element={<RequirePermission p="accounting.view"><AccountingPage /></RequirePermission>} />

        <Route path="stock-reports" element={<RequirePermission p="stock_reports.view"><StockReportsPage /></RequirePermission>} />
        <Route path="stock-dashboard" element={<RequirePermission p="stock.view"><StockDashboardPage /></RequirePermission>} />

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
