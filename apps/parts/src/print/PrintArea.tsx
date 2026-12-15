import type { ReactNode } from "react";
import { createPortal } from "react-dom";

/** Content rendered only when printing (see @media print in index.css). */
export function PrintArea({ children }: { children: ReactNode }) {
  const root = document.getElementById("print-root");
  return root ? createPortal(<div dir="rtl" className="text-[12px] text-black">{children}</div>, root) : null;
}

export function printNow() {
  setTimeout(() => window.print(), 50);
}

export function PrintHeader({ store, title, number, date }: { store: Record<string, string>; title: string; number: string; date: string }) {
  return (
    <div className="mb-5 flex items-start justify-between border-b-2 border-black pb-3">
      <div className="flex items-center gap-3">
        <img src="/nano-logo.svg" alt="" className="size-14" />
        <div>
          <div className="text-xl font-extrabold">{store.store_name}</div>
          {store.store_address && <div>{store.store_address}</div>}
          {store.store_phone && <div className="ltr text-right">{store.store_phone}</div>}
        </div>
      </div>
      <div className="text-left">
        <div className="text-lg font-bold">{title}</div>
        <div className="ltr">{number}</div>
        <div>{date}</div>
      </div>
    </div>
  );
}
