import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { applyAdmin, planAdmin, type AdminRequest } from "./api";
import { InfoBar } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import {
  Dialog,
  DialogBody,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "../../components/ui/dialog";
import { useT } from "../../lib/i18n";

/** A step that needs administrator: what the script would change (run without
 *  elevation), then "Aplicar", which makes Windows ask. */
export function AdminDialog({ request, onClose }: { request: AdminRequest | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const cancelRef = useRef<HTMLButtonElement>(null);
  const plan = useQuery({
    queryKey: ["admin-plan", request],
    queryFn: () => planAdmin(request!),
    enabled: request !== null,
    gcTime: 0,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: () => applyAdmin(request!),
    // The screens that showed the problem read the machine again.
    onSettled: () => qc.invalidateQueries(),
  });
  useEffect(() => {
    if (request === null) apply.reset();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request]);

  const done = apply.isSuccess && apply.data !== null;
  const output = done ? apply.data!.output : plan.data?.output;
  return (
    <Dialog open={request !== null} onOpenChange={(o) => !o && !apply.isPending && onClose()}>
      <DialogContent
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          cancelRef.current?.focus();
        }}
      >
        <DialogBody>
          <DialogTitle>{t("doctor.admin.title")}</DialogTitle>
          <DialogDescription className="text-fg-2">
            {done ? t("doctor.admin.ran") : t("doctor.admin.description")}
          </DialogDescription>
          {plan.isPending && request && <p className="text-body text-fg-2">{t("doctor.admin.planning")}</p>}
          {plan.isError && (
            <InfoBar status="error" title={t("doctor.admin.planFailed")} detail={String(plan.error)} />
          )}
          {output !== undefined && (
            <pre className="selectable scroll max-h-64 text-mono whitespace-pre-wrap text-fg-2">{output}</pre>
          )}
          {plan.data && !plan.data.ok && !done && (
            <InfoBar status="warning" title={t("doctor.admin.stopped")} />
          )}
          {apply.isSuccess && apply.data === null && (
            <InfoBar status="info" title={t("doctor.admin.refused")} />
          )}
          {apply.isError && (
            <InfoBar status="error" title={t("doctor.admin.failed")} detail={String(apply.error)} />
          )}
          {done && (
            <InfoBar
              status={apply.data!.ok ? "ok" : "error"}
              title={apply.data!.ok ? t("doctor.admin.done") : t("doctor.admin.failed")}
            />
          )}
        </DialogBody>
        <DialogFooter>
          {!done && (
            <Button
              variant="accent"
              disabled={!plan.data?.ok || apply.isPending}
              onClick={() => apply.mutate()}
            >
              {apply.isPending ? t("common.actions.applying") : t("doctor.admin.apply")}
            </Button>
          )}
          <DialogClose asChild>
            <Button ref={cancelRef} disabled={apply.isPending}>
              {done ? t("common.actions.close") : t("common.actions.cancel")}
            </Button>
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** "Resolver…" with its own dialog, for the screens that show the command. */
export function AdminButton({
  request,
  variant = "standard",
}: {
  request: AdminRequest;
  variant?: "accent" | "standard";
}) {
  const t = useT();
  const [open, setOpen] = useState<AdminRequest | null>(null);
  return (
    <>
      <Button variant={variant} className="shrink-0" onClick={() => setOpen(request)}>
        {t("doctor.finding.resolve")}
      </Button>
      <AdminDialog request={open} onClose={() => setOpen(null)} />
    </>
  );
}
