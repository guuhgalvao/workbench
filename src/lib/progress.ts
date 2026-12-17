// A smooth percent for the bars (02/12/2026). The stage says where a job is;
// inside a long step (a scaffolder, `composer create-project`) nothing new
// arrives for a minute, so the bar creeps on its own: it eases towards the
// end of the band of the step (never past 92 % of it), faster when the
// command writes lines, and never goes back.
import { useEffect, useRef, useState } from "react";

import type { Stage } from "./api";
import type { DeleteStep, NewStep } from "../features/projects/api";
import { stagePercent } from "./stages";

/** How long each step of a new project usually takes, in seconds. */
const TAU: Partial<Record<NewStep | DeleteStep, number>> = {
  create: 60,
  download: 25,
  front: 90,
  migrate: 15,
  database: 6,
  site: 6,
  discover: 6,
  move: 3,
  // Excluir projeto.
  "drop-database": 10,
  deps: 8,
  "trash-folder": 8,
  unsite: 4,
  unshare: 3,
  "trash-files": 2,
};

/** The percent of a running job, moving smoothly; `null`: no total known. */
export function useSmoothPercent(stage: Stage | null, running: boolean): number | null {
  const [now, setNow] = useState(() => Date.now());
  const start = useRef<{ key: string; at: number }>({ key: "", at: Date.now() });
  const shown = useRef(0);
  const isStep = stage?.stage === "step";
  // The clock only ticks while a step runs.
  useEffect(() => {
    if (!running || !isStep) return;
    const t = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(t);
  }, [running, isStep]);
  if (!running) {
    shown.current = 0;
    return null;
  }
  let value: number | null;
  if (stage?.stage === "step") {
    const id = `${stage.done}:${stage.key}`;
    if (start.current.key !== id) start.current = { key: id, at: now };
    const t = (now - start.current.at) / 1000;
    const tau = TAU[stage.key] ?? 10;
    const f = Math.min(0.92, 1 - Math.exp(-(t / tau + stage.lines / 60)));
    value = stage.from + (stage.to - stage.from) * f;
  } else {
    value = stagePercent(stage);
  }
  if (value === null) return null;
  // Never back (a new step starts where the last one stood, or after).
  shown.current = Math.max(shown.current, value);
  return shown.current;
}
