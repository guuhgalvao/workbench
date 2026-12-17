// Building blocks of a Settings-style page: header, group, card, expander,
// rows inside an expander and the InfoBar; since phase 17, the pieces of
// components/settings/ too (lists, tables, empty and loading states, the
// sticky bar, the segmented control).
import type { ReactNode } from "react";

import { useT } from "../lib/i18n";
import { useNavigation } from "../lib/navigation";
import { areaColor, descriptionKey, PAGE, titleKey, type Page } from "../lib/pages";
import { cn } from "../lib/utils";
import { FluentIcon, G } from "./FluentIcon";
import { hasIllustration, Illustration } from "./illustrations";
import { StatusIcon, type Status } from "./StatusIcon";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "./ui/collapsible";

/** The header of a page (phase 17): the breadcrumb ("PHP › Extensões",
 * the parent opens), the illustration of the area, the title, the
 * description of the page (from the registry) and the live `subtitle`. */
export function PageHeader({
  title,
  subtitle,
  actions,
  commands,
  page,
}: {
  title?: string;
  subtitle?: ReactNode;
  actions?: ReactNode;
  /** The command bar of the page, right below the title (revision 0.17.x);
   * `actions` stays until every page has moved to it. */
  commands?: ReactNode;
  /** Defaults to the page shown. */
  page?: Page;
}) {
  const t = useT();
  const nav = useNavigation();
  const id = page ?? nav.page;
  const info = PAGE[id];
  const parent = info.parent ? PAGE[info.parent] : null;
  const heading = title ?? t(titleKey(id));
  const art = hasIllustration(id);
  return (
    <header className="flex flex-wrap items-end gap-x-6 gap-y-3 pt-7 pb-2">
      {art && (
        <div className="page-illustration shrink-0" style={{ color: areaColor(info.area) }}>
          <Illustration page={id} />
        </div>
      )}
      <div className="min-w-64 flex-1 basis-64">
        {/* The breadcrumb beside the h1 (not inside: the heading is only
            the page's own title for screen readers). */}
        <div className="flex min-w-0 flex-wrap items-center gap-x-3 text-title">
          {parent && (
            <nav aria-label={t("common.nav.breadcrumb")} className="contents">
              <button
                type="button"
                className="rounded-control text-fg-2 hover:text-fg-1"
                onClick={() => nav.open(parent.id)}
              >
                {t(titleKey(parent.id))}
              </button>
              <FluentIcon glyph={G.chevronRight} size={16} className="breadcrumb-chevron text-fg-2" />
            </nav>
          )}
          <h1 className="min-w-0 text-title">{heading}</h1>
        </div>
        {art && <p className="mt-1 text-body text-fg-2">{t(descriptionKey(id))}</p>}
        {subtitle && <p className={cn("text-fg-2", art ? "mt-0.5 text-caption" : "mt-1 text-body")}>{subtitle}</p>}
      </div>
      {(commands || actions) && (
        <div className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-2">
          {commands}
          {actions}
        </div>
      )}
    </header>
  );
}

export function SettingsGroup({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-1">
      {title && <h2 className="mt-5 mb-1 text-body-strong">{title}</h2>}
      {children}
    </section>
  );
}

function CardHeader({
  icon,
  title,
  description,
  children,
}: {
  icon?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <>
      {icon && <span className="flex w-5 shrink-0 justify-center text-fg-1">{icon}</span>}
      <div className="min-w-0 flex-1 basis-44 text-start">
        <div className="text-body">{title}</div>
        {description && <div className="text-caption text-fg-2">{description}</div>}
      </div>
      {/* In a narrow card (a half column of the dashboard, a narrow window)
          the controls go below the text instead of squeezing it. */}
      {children && <div className="ms-auto flex shrink-0 flex-wrap items-center justify-end gap-2">{children}</div>}
    </>
  );
}

/** A Settings card: icon, title, description and a control on the right.
 * With `onClick`, the whole card is a button with a chevron (it opens a
 * subpage); `compact` for the rows of a list. */
export function SettingsCard({
  icon,
  title,
  description,
  children,
  className,
  onClick,
  compact,
}: {
  icon?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  className?: string;
  onClick?: () => void;
  compact?: boolean;
}) {
  const base = cn(
    "flex flex-wrap items-center gap-x-4 gap-y-2 rounded-control border border-card-stroke bg-card px-4",
    compact ? "min-h-12 py-2" : "min-h-[68px] py-3",
    className,
  );
  if (onClick) {
    return (
      <button
        type="button"
        onClick={onClick}
        className={cn(base, "w-full text-start transition-colors duration-150 hover:bg-card-hover active:bg-card-secondary")}
      >
        <CardHeader icon={icon} title={title} description={description}>
          {children}
        </CardHeader>
        <FluentIcon glyph={G.chevronRight} size={12} className="breadcrumb-chevron shrink-0 text-fg-2" />
      </button>
    );
  }
  return (
    <div className={base}>
      <CardHeader icon={icon} title={title} description={description}>
        {children}
      </CardHeader>
    </div>
  );
}

/** A Settings expander: the header toggles the content below it. Controls in
 * the header (`actions`) do not toggle it. */
export function Expander({
  icon,
  title,
  description,
  actions,
  open,
  onOpenChange,
  defaultOpen,
  children,
}: {
  icon?: ReactNode;
  title: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const t = useT();
  return (
    <Collapsible
      open={open}
      onOpenChange={onOpenChange}
      defaultOpen={defaultOpen}
      className="group/exp rounded-control border border-card-stroke bg-card"
    >
      <div className="relative flex min-h-[68px] items-center gap-4 rounded-control px-4 py-3 transition-colors duration-150 hover:bg-card-hover">
        <CollapsibleTrigger className="absolute inset-0 rounded-control" aria-label={t("common.actions.expand")} />
        <CardHeader icon={icon} title={title} description={description} />
        {actions && <div className="relative flex shrink-0 items-center gap-2">{actions}</div>}
        <span className="pointer-events-none flex size-8 shrink-0 items-center justify-center rounded-control text-fg-1">
          <FluentIcon
            glyph={G.chevronDown}
            size={12}
            className="transition-transform duration-150 group-data-[state=open]/exp:rotate-180"
          />
        </span>
      </div>
      <CollapsibleContent className="expander-content">
        <div className="border-t border-card-stroke bg-card-secondary">{children}</div>
      </CollapsibleContent>
    </Collapsible>
  );
}

/** A row inside an expander, aligned with the header text. */
export function ExpanderRow({
  title,
  description,
  children,
  className,
}: {
  title?: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex min-h-12 items-center gap-4 border-t border-divider py-3 ps-[52px] pe-4 first:border-t-0",
        className,
      )}
    >
      <div className="min-w-64 flex-1 basis-64">
        {title && <div className="text-body">{title}</div>}
        {description && <div className="text-caption text-fg-2">{description}</div>}
      </div>
      {children && <div className="flex shrink-0 flex-wrap items-center gap-2">{children}</div>}
    </div>
  );
}

const barBg: Record<Status, string> = {
  ok: "bg-success-bg",
  warning: "bg-caution-bg",
  error: "bg-critical-bg",
  info: "bg-card",
};

/** WinUI InfoBar. `detail`: a technical text (an error of the core, in
 * English) shown as code that can be selected and copied; `onDismiss` adds
 * the close button. */
export function InfoBar({
  status,
  title,
  children,
  action,
  detail,
  onDismiss,
}: {
  status: Status;
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
  detail?: string;
  onDismiss?: () => void;
}) {
  const t = useT();
  return (
    <div
      role={status === "error" ? "alert" : "status"}
      className={cn(
        "flex min-h-12 items-start gap-3 rounded-control border border-card-stroke px-4 py-3",
        barBg[status],
      )}
    >
      <StatusIcon status={status} className="mt-0.5" />
      <div className="min-w-64 flex-1 basis-64">
        <span className="text-body-strong">{title}</span>
        {children && <span className="ms-3 text-body">{children}</span>}
        {detail && (
          <code className="selectable mt-1 block text-caption break-words whitespace-pre-wrap text-fg-2">{detail}</code>
        )}
      </div>
      {action}
      {onDismiss && (
        <button
          type="button"
          aria-label={t("common.actions.close")}
          onClick={onDismiss}
          className="flex size-6 shrink-0 items-center justify-center rounded-control hover:bg-subtle-hover"
        >
          <FluentIcon glyph={G.dismiss} size={10} />
        </button>
      )}
    </div>
  );
}

export { CommandBar, type Command } from "./settings/CommandBar";
export { MoreMenu, MenuItems, useRowMenu, type MenuItem } from "./settings/MoreMenu";
export { DataTable, type Column } from "./settings/DataTable";
export { EmptyState } from "./settings/EmptyState";
export { LoadingState } from "./settings/LoadingState";
export { Segmented } from "./settings/Segmented";
export { SettingsList, SettingsListRow } from "./settings/SettingsList";
export { StickyBar } from "./settings/StickyBar";
