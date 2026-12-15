import type { ReactNode } from "react";
import { ShieldX } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import type { Permission } from "../lib/permissions";
import { EmptyState } from "../components/ui";

export function RequirePermission({ p, children }: { p: Permission; children: ReactNode }) {
  const { can } = useAuth();
  if (!can(p)) {
    return <EmptyState icon={<ShieldX className="size-12" />} title="شما به این بخش دسترسی ندارید">برای دریافت دسترسی با مدیر فروشگاه تماس بگیرید.</EmptyState>;
  }
  return <>{children}</>;
}
