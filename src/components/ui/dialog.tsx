// shadcn/ui dialog, restyled as the WinUI ContentDialog: smoke layer, 8px
// corners, content on --dialog and the buttons on a footer band.
import * as React from "react";
import * as DialogPrimitive from "@radix-ui/react-dialog";

import { cn } from "../../lib/utils";

function Dialog(props: React.ComponentProps<typeof DialogPrimitive.Root>) {
  return <DialogPrimitive.Root data-slot="dialog" {...props} />;
}

function DialogContent({
  className,
  children,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Content>) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className="dialog-smoke fixed inset-0 z-50 bg-smoke" />
      <DialogPrimitive.Content
        data-slot="dialog-content"
        className={cn(
          "dialog-content fixed top-1/2 left-1/2 z-50 flex max-h-[calc(100%-48px)] w-[calc(100%-48px)] max-w-[548px] min-w-[320px] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-overlay border border-control-stroke bg-dialog shadow-[0_32px_64px_rgba(0,0,0,0.19),0_2px_21px_rgba(0,0,0,0.15)] focus:outline-none",
          className,
        )}
        {...props}
      >
        {children}
      </DialogPrimitive.Content>
    </DialogPrimitive.Portal>
  );
}

function DialogBody({ className, ...props }: React.ComponentProps<"div">) {
  return <div className={cn("scroll flex flex-col gap-3 p-6", className)} {...props} />;
}

function DialogFooter({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      className={cn(
        "grid auto-cols-fr grid-flow-col gap-2 border-t border-card-stroke bg-dialog-footer p-6",
        className,
      )}
      {...props}
    />
  );
}

function DialogTitle({ className, ...props }: React.ComponentProps<typeof DialogPrimitive.Title>) {
  return <DialogPrimitive.Title className={cn("text-subtitle", className)} {...props} />;
}

function DialogDescription({
  className,
  ...props
}: React.ComponentProps<typeof DialogPrimitive.Description>) {
  return <DialogPrimitive.Description className={cn("text-body", className)} {...props} />;
}

const DialogClose = DialogPrimitive.Close;

export { Dialog, DialogContent, DialogBody, DialogFooter, DialogTitle, DialogDescription, DialogClose };
