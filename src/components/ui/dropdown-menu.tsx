// shadcn/ui dropdown menu, restyled as the WinUI MenuFlyout: radius 8, rows
// of 32 px, the glyph at the start, a thin separator, a red destructive item.
import * as React from "react";
import * as Menu from "@radix-ui/react-dropdown-menu";

import { cn } from "../../lib/utils";

const DropdownMenu = Menu.Root;
const DropdownMenuTrigger = Menu.Trigger;

function DropdownMenuContent({
  className,
  sideOffset = 4,
  align = "end",
  ...props
}: React.ComponentProps<typeof Menu.Content>) {
  return (
    <Menu.Portal>
      <Menu.Content
        data-slot="dropdown-menu-content"
        sideOffset={sideOffset}
        align={align}
        collisionPadding={8}
        className={cn(
          "z-50 min-w-48 max-w-80 rounded-overlay border border-card-stroke bg-dialog p-1 text-body text-fg-1 shadow-lg",
          className,
        )}
        {...props}
      />
    </Menu.Portal>
  );
}

function DropdownMenuItem({
  className,
  danger,
  ...props
}: React.ComponentProps<typeof Menu.Item> & { danger?: boolean }) {
  return (
    <Menu.Item
      data-slot="dropdown-menu-item"
      className={cn(
        "relative flex min-h-8 cursor-default items-center gap-3 rounded-control px-3 text-start outline-none select-none",
        "data-[highlighted]:bg-subtle-hover active:bg-subtle-pressed",
        "data-[disabled]:pointer-events-none data-[disabled]:text-fg-disabled",
        danger && "text-critical",
        className,
      )}
      {...props}
    />
  );
}

function DropdownMenuSeparator({ className, ...props }: React.ComponentProps<typeof Menu.Separator>) {
  return <Menu.Separator className={cn("mx-1 my-1 h-px bg-divider", className)} {...props} />;
}

export { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger };
