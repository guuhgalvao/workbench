import type { ReactNode } from "react";

/** The bar that stays at the bottom of the page while there is something to
 * save or apply (the Profile and the Cleanup): a text on the start, the
 * buttons on the end. */
export function StickyBar({ children, actions }: { children?: ReactNode; actions: ReactNode }) {
  return (
    <div className="sticky bottom-0 z-10 -mx-4 mt-4 flex items-center gap-4 rounded-t-overlay border border-b-0 border-card-stroke bg-dialog px-4 py-3 shadow-[0_-8px_16px_rgba(0,0,0,0.08)]">
      <div className="min-w-0 flex-1 text-body text-fg-2">{children}</div>
      <div className="flex shrink-0 items-center gap-2">{actions}</div>
    </div>
  );
}
