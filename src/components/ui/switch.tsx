// shadcn/ui switch, restyled as the WinUI ToggleSwitch (40×20, 12px knob).
import * as React from "react";
import * as SwitchPrimitive from "@radix-ui/react-switch";

import { cn } from "../../lib/utils";

function Switch({ className, ...props }: React.ComponentProps<typeof SwitchPrimitive.Root>) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className={cn(
        "group peer inline-flex h-5 w-10 shrink-0 items-center rounded-full border transition-colors duration-150",
        "border-control-strong bg-control hover:bg-control-hover",
        "data-[state=checked]:border-accent data-[state=checked]:bg-accent data-[state=checked]:hover:bg-accent/90",
        "disabled:border-fg-disabled disabled:bg-transparent",
        className,
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className={cn(
          "pointer-events-none block size-3 rounded-full transition-all duration-150",
          "translate-x-[3px] bg-fg-2 group-hover:size-3.5 group-hover:translate-x-[2px]",
          "data-[state=checked]:translate-x-[23px] data-[state=checked]:bg-on-accent group-hover:data-[state=checked]:translate-x-[21px]",
          "group-disabled:bg-fg-disabled",
        )}
      />
    </SwitchPrimitive.Root>
  );
}

export { Switch };
