// shadcn/ui button, restyled as a WinUI button (standard, accent, subtle).
import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from "../../lib/utils";

const buttonVariants = cva(
  "inline-flex min-h-8 shrink-0 items-center justify-center gap-2 rounded-control px-3 text-body whitespace-nowrap transition-colors duration-150 disabled:pointer-events-none",
  {
    variants: {
      variant: {
        standard:
          "border border-control-stroke border-b-control-stroke-bottom bg-control text-fg-1 hover:bg-control-hover active:bg-control-pressed active:text-fg-2 active:border-b-control-stroke disabled:text-fg-disabled",
        accent:
          "border border-white/8 border-b-black/30 bg-accent text-on-accent hover:bg-accent/90 active:bg-accent/80 active:border-b-white/8 disabled:bg-fg-disabled disabled:border-transparent",
        subtle:
          "border border-transparent bg-transparent text-fg-1 hover:bg-subtle-hover active:bg-subtle-pressed active:text-fg-2 disabled:text-fg-disabled",
      },
      size: {
        default: "",
        icon: "size-8 px-0",
      },
    },
    defaultVariants: {
      variant: "standard",
      size: "default",
    },
  },
);

function Button({
  className,
  variant,
  size,
  asChild = false,
  type = "button",
  ...props
}: React.ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean;
  }) {
  const Comp = asChild ? Slot : "button";
  return (
    <Comp
      data-slot="button"
      type={type}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  );
}

export { Button, buttonVariants };
