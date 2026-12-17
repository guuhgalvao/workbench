import type { ReactNode } from "react";

import { cn } from "../../lib/utils";

export type Column<R> = {
  key: string;
  header: ReactNode;
  cell: (row: R) => ReactNode;
  align?: "start" | "center" | "end";
  /** A CSS width, e.g. "30%" or "120px". */
  width?: string;
  /** The row header (read first by screen readers). */
  rowHeader?: boolean;
};

const alignClass = { start: "text-start", center: "text-center", end: "text-end" } as const;

/** A simple table inside a card, with a sticky header. */
export function DataTable<R>({
  caption,
  columns,
  rows,
  rowKey,
  empty,
  className,
}: {
  /** Read by screen readers (not shown). */
  caption: string;
  columns: Column<R>[];
  rows: R[];
  rowKey: (row: R) => string;
  empty?: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("overflow-auto rounded-control border border-card-stroke bg-card", className)}>
      <table className="w-full border-collapse text-body">
        <caption className="sr-only">{caption}</caption>
        <thead className="sticky top-0 bg-card-secondary backdrop-blur">
          <tr>
            {columns.map((c) => (
              <th
                key={c.key}
                scope="col"
                style={c.width ? { width: c.width } : undefined}
                className={cn("px-3 py-2 text-caption font-semibold text-fg-2", alignClass[c.align ?? "start"])}
              >
                {c.header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.length === 0 && empty && (
            <tr>
              <td colSpan={columns.length} className="px-3 py-4 text-center text-fg-2">
                {empty}
              </td>
            </tr>
          )}
          {rows.map((r) => (
            <tr key={rowKey(r)} className="border-t border-divider hover:bg-card-hover">
              {columns.map((c) => {
                const cls = cn("px-3 py-2 align-middle", alignClass[c.align ?? "start"]);
                return c.rowHeader ? (
                  <th key={c.key} scope="row" className={cn(cls, "font-normal")}>
                    {c.cell(r)}
                  </th>
                ) : (
                  <td key={c.key} className={cls}>
                    {c.cell(r)}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
