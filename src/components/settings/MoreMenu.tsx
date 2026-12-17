// The "…" of a row (revision 0.17.x): the secondary actions of a row in a
// WinUI MenuFlyout, also opened by the right click on the row. One main
// action stays visible on the row; everything else lives here, the
// destructive ones last, after a separator.
import { useState, type MouseEvent } from "react";

import { useT } from "../../lib/i18n";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { FluentIcon, G } from "../FluentIcon";

export type MenuItem = {
  label: string;
  /** A Segoe Fluent Icons code point (`G.…`). */
  glyph?: string;
  onSelect: () => void;
  /** Red, and after a separator. */
  danger?: boolean;
  disabled?: boolean;
  /** A toggle: shows a check mark when on. */
  checked?: boolean;
};

/** The state of a row's menu, so the right click on the row opens the same
 * menu as the "…" button. */
export function useRowMenu() {
  const [open, setOpen] = useState(false);
  return {
    open,
    onOpenChange: setOpen,
    /** Put on the row. A right click on a control keeps its own behaviour. */
    onContextMenu: (e: MouseEvent) => {
      if ((e.target as HTMLElement).closest("input, textarea, a")) return;
      e.preventDefault();
      setOpen(true);
    },
  };
}

export function MenuItems({ items }: { items: MenuItem[] }) {
  const safe = items.filter((i) => !i.danger);
  const danger = items.filter((i) => i.danger);
  const row = (i: MenuItem) => (
    <DropdownMenuItem key={i.label} danger={i.danger} disabled={i.disabled} onSelect={i.onSelect}>
      <span className="flex w-4 justify-center">
        {i.glyph && <FluentIcon glyph={i.glyph} size={16} />}
      </span>
      <span className="min-w-0 flex-1 truncate">{i.label}</span>
      {i.checked && <FluentIcon glyph={G.check} size={14} />}
    </DropdownMenuItem>
  );
  return (
    <>
      {safe.map(row)}
      {safe.length > 0 && danger.length > 0 && <DropdownMenuSeparator />}
      {danger.map(row)}
    </>
  );
}

/** The "…" button with its menu. Pass `menu` (from `useRowMenu`) to share
 * the state with the right click on the row. */
export function MoreMenu({
  items,
  label,
  menu,
}: {
  items: MenuItem[];
  /** The accessible name; "More actions" by default. */
  label?: string;
  menu?: Pick<ReturnType<typeof useRowMenu>, "open" | "onOpenChange">;
}) {
  const t = useT();
  const shown = items.filter(Boolean);
  if (shown.length === 0) return null;
  const name = label ?? t("common.actions.more");
  return (
    // Not modal: a modal menu leaves `pointer-events: none` on the body when
    // an item opens a dialog, and the whole window stops answering.
    <DropdownMenu modal={false} open={menu?.open} onOpenChange={menu?.onOpenChange}>
      <DropdownMenuTrigger asChild>
        <Button variant="subtle" size="icon" aria-label={name} title={name}>
          <FluentIcon glyph={G.more} size={16} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        <MenuItems items={shown} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
