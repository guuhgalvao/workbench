// The ContentDialog frame of every confirmation: the title, the body, the
// default button and "Cancelar", which takes the focus (the safe choice).
import { useRef, type ReactNode } from "react";

import { useT } from "../lib/i18n";
import { cn } from "../lib/utils";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogBody,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "./ui/dialog";

export function ConfirmDialog({
  open,
  onClose,
  title,
  description,
  children,
  confirm,
  onConfirm,
  canConfirm = true,
  busy = false,
  done = false,
  width = "max-w-[640px]",
  extra,
  focusCancel = true,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  /** The label of the default button; without it, only "Fechar". */
  confirm?: string;
  onConfirm?: () => void;
  canConfirm?: boolean;
  busy?: boolean;
  /** After the action: the default button goes, "Cancelar" turns "Fechar". */
  done?: boolean;
  /** A Tailwind max-width class. */
  width?: string;
  /** More buttons, before the default one. */
  extra?: ReactNode;
  /** False: the dialog's own field (autoFocus) keeps the focus. */
  focusCancel?: boolean;
}) {
  const t = useT();
  const cancelRef = useRef<HTMLButtonElement>(null);
  const closing = done || !confirm;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        className={cn(width)}
        onOpenAutoFocus={(e) => {
          if (!focusCancel) return;
          e.preventDefault();
          cancelRef.current?.focus();
        }}
      >
        <DialogBody>
          <DialogTitle>{title}</DialogTitle>
          {description !== undefined ? (
            <DialogDescription className="text-fg-2">{description}</DialogDescription>
          ) : (
            <DialogDescription className="sr-only">{title}</DialogDescription>
          )}
          {children}
        </DialogBody>
        <DialogFooter>
          {extra}
          {!closing && (
            <Button variant="accent" disabled={!canConfirm || busy} onClick={onConfirm}>
              {busy ? t("common.actions.applying") : confirm}
            </Button>
          )}
          <DialogClose asChild>
            <Button ref={cancelRef}>{closing ? t("common.actions.close") : t("common.actions.cancel")}</Button>
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
