// The command bar of a page (revision 0.17.x), as the WinUI CommandBar: the
// commands that matter most stay visible with icon and a short label; the
// rest goes to the "…". Always right below the title, so a command is in
// the same place on every page.
import type { ReactNode } from "react";

import { cn } from "../../lib/utils";
import { Button } from "../ui/button";
import { FluentIcon } from "../FluentIcon";
import { MoreMenu, type MenuItem } from "./MoreMenu";

export type Command = {
  label: string;
  glyph?: string;
  onClick: () => void;
  /** The one main command of the page (at most one). */
  accent?: boolean;
  disabled?: boolean;
  title?: string;
};

export function CommandBar({
  primary = [],
  more = [],
  children,
  className,
}: {
  /** Up to four. */
  primary?: Command[];
  more?: MenuItem[];
  /** Extra controls after the commands (a progress, a search box). */
  children?: ReactNode;
  className?: string;
}) {
  return (
    <div role="toolbar" className={cn("flex min-w-0 flex-wrap items-center justify-end gap-2", className)}>
      {primary.map((c) => (
        <Button
          key={c.label}
          variant={c.accent ? "accent" : "standard"}
          disabled={c.disabled}
          title={c.title}
          onClick={c.onClick}
        >
          {c.glyph && <FluentIcon glyph={c.glyph} size={16} />}
          {c.label}
        </Button>
      ))}
      {children}
      <MoreMenu items={more} />
    </div>
  );
}
