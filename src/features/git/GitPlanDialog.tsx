// The confirmation before a file of the user is written (phase 18): the masked
// diff, where it is, where the backup goes. "Apply" writes the plan the app is
// holding; closing the dialog drops it.
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { DiffView, Loading } from "../../components/VersionDialogs";
import { InfoBar } from "../../components/Settings";
import { Trans, useT } from "../../lib/i18n";
import { applyGitPlan, cancelGitPlan, type GitPlan } from "./api";

/** A plan to ask for; a new `id` every time, so the plan is made again. */
export type PlanRequest = { id: number; title: string; plan: () => Promise<GitPlan> };

const MONO = <span className="selectable text-mono" />;

export function GitPlanDialog({ req, onClose }: { req: PlanRequest | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const plan = useQuery({
    queryKey: ["git-plan", req?.id],
    queryFn: () => req!.plan(),
    enabled: req !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: applyGitPlan,
    onSuccess: () => {
      for (const k of ["git-user", "state", "doctor", "tool-catalog"]) qc.invalidateQueries({ queryKey: [k] });
    },
  });
  const close = () => {
    if (!apply.isSuccess) void cancelGitPlan();
    apply.reset();
    onClose();
  };
  const p = plan.data;
  return (
    <ConfirmDialog
      open={req !== null}
      onClose={close}
      title={req?.title}
      description={t("git.plan.description")}
      confirm={t("git.plan.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p && p.changed && !apply.isSuccess}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading q={plan} what={t("git.plan.planning")} />
      {p && !apply.isSuccess && (
        <div className="flex flex-col gap-2 text-body">
          <p>
            <Trans text={t("git.plan.file", { path: p.path })} components={{ code: MONO }} />
          </p>
          <DiffView hunks={p.hunks} what={p.path} />
          {p.exists && p.changed && (
            <p className="text-caption text-fg-2">
              <Trans text={t("git.plan.backup", { dir: p.backup })} components={{ code: MONO }} />
            </p>
          )}
        </div>
      )}
      {apply.isError && <InfoBar status="error" title={t("git.plan.failed")} detail={String(apply.error)} />}
      {apply.isSuccess && <InfoBar status="ok" title={t("git.plan.done")} />}
    </ConfirmDialog>
  );
}
