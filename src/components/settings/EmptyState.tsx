import type { ReactNode } from "react";

import { FluentIcon } from "../FluentIcon";

/** "Nothing here yet": one way for every screen (icon, text, an action). */
export function EmptyState({
  glyph,
  title,
  description,
  action,
}: {
  glyph: string;
  title: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center gap-2 rounded-control border border-card-stroke bg-card px-6 py-8 text-center">
      <FluentIcon glyph={glyph} size={28} className="text-fg-3" />
      <div className="text-body-strong">{title}</div>
      {description && <div className="max-w-[460px] text-body text-fg-2">{description}</div>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  );
}
