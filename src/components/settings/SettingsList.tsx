import type { ReactNode } from "react";

import { cn } from "../../lib/utils";

/** Rows of data inside one card (what used to be a bare <ul> or <pre>). */
export function SettingsList({
  label,
  children,
  className,
}: {
  /** The accessible name of the list. */
  label?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <ul aria-label={label} className={cn("flex flex-col rounded-control border border-card-stroke bg-card", className)}>
      {children}
    </ul>
  );
}

/** A row of a SettingsList: icon, title, description and controls. */
export function SettingsListRow({
  icon,
  title,
  description,
  children,
  className,
}: {
  icon?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <li className={cn("flex min-h-12 items-center gap-4 border-t border-divider px-4 py-2 first:border-t-0", className)}>
      {icon && <span className="flex w-5 shrink-0 justify-center text-fg-1">{icon}</span>}
      <div className="min-w-0 flex-1">
        <div className="text-body break-words">{title}</div>
        {description && <div className="text-caption break-words text-fg-2">{description}</div>}
      </div>
      {children && <div className="flex shrink-0 flex-wrap items-center gap-2">{children}</div>}
    </li>
  );
}
