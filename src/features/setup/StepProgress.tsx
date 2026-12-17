// How far a job made of steps is (the setup, an import): the whole job in
// one bar, "Passo 3 de 9 · 41%", and below it the step and what it is doing
// (a download, an extraction). The downloads of a step replace `stage`; the
// step itself stays in `job.step`.
import { useRef } from "react";

import type { Job, Stage } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { newStepText, stagePercent, stageText } from "../../lib/stages";
import type { Item } from "./api";

type StepStage = Extract<Stage, { stage: "step" }>;

/** 0 to 100 for the whole job; `null` before the first step (what runs
 * then, the `cacert.pem` of an import, is not a part of the steps: its
 * percent would hold the bar, which never goes back). */
export function overallPercent(job: Job): number | null {
  const step = job.step?.stage === "step" ? (job.step as StepStage) : null;
  if (!step) return null;
  const inner = job.stage && job.stage.stage !== "step" ? stagePercent(job.stage) : 0;
  return Math.round(step.from + (step.to - step.from) * ((inner ?? 0) / 100));
}

export function StepProgress({ job }: { job: Job }) {
  const t = useT();
  // Never back: a new step starts where the last one stood.
  const shown = useRef({ id: job.id, value: 0 });
  if (shown.current.id !== job.id) shown.current = { id: job.id, value: 0 };
  const percent = overallPercent(job);
  if (percent !== null) shown.current.value = Math.max(shown.current.value, percent);
  const value = shown.current.value;

  const step = job.step?.stage === "step" ? (job.step as StepStage) : null;
  const inner = job.stage && job.stage.stage !== "step" ? job.stage : null;
  const name = step
    ? [newStepText(step.key), step.line ? t(`setup.items.${step.line as Item}`) : null].filter(Boolean).join(" · ")
    : t("setup.progress.running");
  return (
    <div className="flex flex-col gap-2 rounded-control border border-card-stroke bg-card px-4 py-3">
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-body-strong">
          {step
            ? t("setup.progress.overall", { n: step.done + 1, total: step.total, percent: value })
            : t("setup.progress.running")}
        </span>
      </div>
      <progress className="w-full" max={100} value={step ? value : undefined} />
      <p className="text-caption text-fg-2">
        {name}
        {inner && ` — ${stageText(inner, "project")}`}
      </p>
    </div>
  );
}
