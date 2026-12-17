// The assistant of a new root (phase 23): the whole window, without the
// navigation pane. Nothing is changed before "Aplicar".
import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { SCRIPTS_COMMAND, discardSetup, finishSetup, getSetup, planSetup, startSetup } from "./api";
import type { Item, Request, SetupView } from "./api";
import { PasswordField, useDatabasePassword } from "./PasswordField";
import { StepProgress } from "./StepProgress";
import { useJobs } from "../../components/Downloads";
import { G, FluentIcon } from "../../components/FluentIcon";
import { pickImportFile } from "../transfer/api";
import { ImportDialog } from "../transfer/ImportDialog";
import { InfoBar, SettingsGroup } from "../../components/Settings";
import { LoadingState } from "../../components/settings/LoadingState";
import { Button } from "../../components/ui/button";
import type { Job } from "../../lib/api";
import { useT } from "../../lib/i18n";
import { useRoot } from "../../lib/root";

/** The groups of the stack, in the order shown. */
const GROUPS: [group: "languages" | "services" | "web" | "tools", items: Item[]][] = [
  ["languages", ["php", "composer", "node", "pnpm", "yarn", "bun", "deno", "python", "uv", "java"]],
  ["services", ["mysql", "postgresql", "postgis", "mailpit"]],
  ["web", ["nginx", "share"]],
  ["tools", ["git", "sqlite"]],
];

type Step = "welcome" | "stack" | "integration" | "summary" | "progress" | "import";

/** One of the two ways in: the whole card is the button. */
function Choice({ glyph, title, text, onClick }: { glyph: string; title: string; text: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex flex-col items-start gap-2 rounded-control border border-card-stroke bg-card p-5 text-start transition-colors duration-150 hover:bg-card-hover active:bg-card-secondary"
    >
      <FluentIcon glyph={glyph} size={28} className="text-accent-fg" />
      <span className="text-subtitle">{title}</span>
      <span className="text-body text-fg-2">{text}</span>
    </button>
  );
}

/** The end of a job of the assistant: failed, cancelled or done. */
function JobEnd({ job, kind }: { job: Job; kind: "setup" | "import" }) {
  const t = useT();
  if (job.status === "failed")
    return (
      <InfoBar status="error" title={t(kind === "setup" ? "setup.progress.failed" : "transfer.import.failed")} detail={job.message}>
        {kind === "setup" && t("setup.progress.resume")}
      </InfoBar>
    );
  if (job.status === "cancelled") return <InfoBar status="warning" title={t("setup.progress.cancelled")} />;
  if (job.status !== "done") return null;
  const problem = job.outcome?.final_problem;
  return (
    <InfoBar
      status={problem ? "warning" : "ok"}
      title={t(problem ? "transfer.job.partly" : "setup.progress.done")}
      detail={problem ?? undefined}
    >
      {t("setup.progress.doneText")}
    </InfoBar>
  );
}

/** Marks `item` with what it needs, or unmarks it with what needs it. */
function toggle(view: SetupView, marked: Set<Item>, item: Item, on: boolean): Set<Item> {
  const next = new Set(marked);
  if (on) {
    let i: Item | null = item;
    while (i) {
      next.add(i);
      i = view.items.find((x) => x.item === i)?.requires ?? null;
    }
  } else {
    next.delete(item);
    for (const x of view.items) {
      if (x.requires === item && next.has(x.item)) return toggle(view, next, x.item, false);
    }
  }
  return next;
}

function Check({
  checked,
  onChange,
  title,
  note,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  title: string;
  note?: string;
}) {
  return (
    <label className="flex items-start gap-3 rounded-control px-2 py-1.5 text-body hover:bg-subtle-hover">
      <input type="checkbox" className="mt-1" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span className="min-w-0">
        <span className="block">{title}</span>
        {note && <span className="block text-caption text-fg-2 break-all">{note}</span>}
      </span>
    </label>
  );
}

/** The browser mode may open on a step: the page `setup-stack`. */
function devStep(): Step {
  if (!import.meta.env.DEV) return "welcome";
  const page =
    new URLSearchParams(location.search).get("page") ??
    (window as unknown as { __WB_START_PAGE?: string }).__WB_START_PAGE;
  return (page?.match(/^setup-(\w+)$/)?.[1] as Step | undefined) ?? "welcome";
}

export function SetupPage({ onClose }: { onClose: () => void }) {
  const t = useT();
  const root = useRoot();
  const setup = useQuery({ queryKey: ["setup"], queryFn: getSetup, gcTime: 0 });
  const [step, setStep] = useState<Step>(devStep);
  const [marked, setMarked] = useState<Set<Item> | null>(null);
  const [options, setOptions] = useState({ integrate: true, autostart: false, dns: true, https: true });
  // The request of a stopped setup, sent as it was: only the same request
  // goes on from the journal.
  const [resumed, setResumed] = useState<Request | null>(null);
  // What the last click on the stack marked or unmarked besides its item.
  const [notice, setNotice] = useState<string | null>(null);

  const view = setup.data;
  const chosen = marked ?? new Set((view?.suggested ?? []).map((p) => p.item));
  const request: Request = resumed ?? {
    picks: [...chosen].map((item) => ({ item, version: view?.suggested.find((p) => p.item === item)?.version })),
    ...options,
  };

  const plan = useQuery({
    queryKey: ["setup-plan", request],
    queryFn: () => planSetup(request),
    enabled: step === "summary",
    gcTime: 0,
    retry: false,
  });
  const start = useMutation({
    mutationFn: (r: { request: Request; password: string | null }) => startSetup(r.request, r.password),
    onSuccess: () => setStep("progress"),
  });
  const needsPassword = plan.data?.needsPassword ?? false;
  // The password of the databases: generated, may be drawn again or typed.
  const pw = useDatabasePassword(step === "summary" && needsPassword);
  // "Pular" and "Abrir o Workbench": the assistant does not open again.
  const skip = useMutation({ mutationFn: finishSetup, onSuccess: onClose });
  // "Importar configurações": the file chosen.
  const [file, setFile] = useState<string | null>(null);
  const pick = useMutation({ mutationFn: pickImportFile, onSuccess: setFile });
  const discard = useMutation({ mutationFn: discardSetup, onSuccess: () => setup.refetch() });

  const jobs = useJobs();
  const job = jobs.filter((j) => j.kind === "setup").at(-1);
  const importJob = jobs.filter((j) => j.kind === "import").at(-1);

  // A setup or an import already running (the window was closed): only
  // follow it.
  const shown: Step = view?.running
    ? "progress"
    : importJob && (importJob.status === "queued" || importJob.status === "running")
      ? "import"
      : step;

  const mark = (item: Item, on: boolean) => {
    const next = toggle(view!, chosen, item, on);
    const names = [...(on ? next : chosen)]
      .filter((i) => i !== item && chosen.has(i) !== next.has(i))
      .map((i) => t(`setup.items.${i}`))
      .join(", ");
    const by = t(`setup.items.${item}`);
    setNotice(names ? t(on ? "setup.stack.marked" : "setup.stack.unmarked", { names, by }) : null);
    setMarked(next);
  };

  const nav = (back: Step | null, next: { label: string; onClick: () => void; disabled?: boolean }) => (
    <div className="mt-6 flex justify-end gap-2">
      {back && <Button onClick={() => setStep(back)}>{t("setup.back")}</Button>}
      <Button variant="accent" onClick={next.onClick} disabled={next.disabled}>
        {next.label}
      </Button>
    </div>
  );

  return (
    <main id="content" className="scroll h-full w-full bg-layer">
      <div className="mx-auto flex max-w-[720px] flex-col gap-1 px-6 py-8">
        <h1 className="text-title">{t("setup.title")}</h1>
        <p className="text-body text-fg-2 break-all">{t("setup.subtitle", { root })}</p>

        {setup.isPending && <LoadingState />}
        {setup.isError && <InfoBar status="error" title={t("setup.failed")} detail={String(setup.error)} />}

        {view && shown === "welcome" && (
          <>
            {view.stopped && (
              <InfoBar status="warning" title={t("setup.stopped.title")} detail={view.stopped.failed?.message}>
                {t("setup.stopped.text")}
                <div className="mt-2 flex gap-2">
                  <Button
                    onClick={() => {
                      setResumed(view.stopped!.request);
                      setStep("summary");
                    }}
                  >
                    {t("setup.stopped.resume")}
                  </Button>
                  <Button onClick={() => discard.mutate()}>{t("setup.stopped.discard")}</Button>
                </div>
              </InfoBar>
            )}
            <p className="mt-4 text-body">{t("setup.welcome.question")}</p>
            <div className="mt-2 grid grid-cols-2 gap-3">
              <Choice
                glyph={G.add}
                title={t("setup.welcome.title")}
                text={t("setup.welcome.text")}
                onClick={() => {
                  setResumed(null);
                  setStep("stack");
                }}
              />
              <Choice
                glyph={G.download}
                title={t("setup.welcome.importTitle")}
                text={t("setup.welcome.importText")}
                onClick={() => pick.mutate()}
              />
            </div>
            {pick.isError && <InfoBar status="error" title={t("setup.failed")} detail={String(pick.error)} />}
            {file && <ImportDialog file={file} onClose={() => setFile(null)} onStarted={() => setStep("import")} />}
            <div className="mt-6 flex justify-end">
              <button
                type="button"
                className="text-caption text-accent-fg hover:underline disabled:text-fg-disabled"
                disabled={skip.isPending}
                onClick={() => skip.mutate()}
              >
                {t("setup.welcome.skip")}
              </button>
            </div>
          </>
        )}

        {view && shown === "stack" && (
          <>
            {GROUPS.map(([group, items]) => (
              <SettingsGroup key={group} title={t(`setup.groups.${group}`)}>
                <div className="grid grid-cols-2 gap-x-4">
                  {items.map((item) => {
                    const found = view.found.find((d) => d.item === item);
                    const requires = view.items.find((x) => x.item === item)?.requires;
                    const note = found
                      ? t("setup.stack.found", { version: found.version ?? "?", folder: found.folder })
                      : requires
                        ? t("setup.stack.requires", { name: t(`setup.items.${requires}`) })
                        : undefined;
                    return (
                      <Check
                        key={item}
                        checked={chosen.has(item)}
                        onChange={(on) => mark(item, on)}
                        title={t(`setup.items.${item}`)}
                        note={note}
                      />
                    );
                  })}
                </div>
              </SettingsGroup>
            ))}
            {notice && <InfoBar status="info" title={notice} />}
            {view.found.length > 0 && <InfoBar status="info" title={t("setup.stack.keptTitle")}>{t("setup.stack.kept")}</InfoBar>}
            {nav("welcome", { label: t("setup.next"), onClick: () => setStep("integration") })}
          </>
        )}

        {view && shown === "integration" && (
          <>
            <SettingsGroup title={t("setup.integration.title")}>
              <Check
                checked={options.integrate}
                onChange={(integrate) => setOptions({ ...options, integrate })}
                title={t("setup.integration.path")}
                note={t("setup.integration.pathNote")}
              />
              <Check
                checked={options.autostart}
                onChange={(autostart) => setOptions({ ...options, autostart })}
                title={t("setup.integration.autostart")}
              />
              <Check
                checked={options.dns}
                onChange={(dns) => setOptions({ ...options, dns })}
                title={t("setup.integration.dns")}
                note={t("setup.integration.dnsNote")}
              />
              <Check
                checked={options.https}
                onChange={(https) => setOptions({ ...options, https })}
                title={t("setup.integration.https")}
                note={t("setup.integration.httpsNote")}
              />
            </SettingsGroup>
            <p className="mt-2 text-caption text-fg-2">{t("setup.integration.terminal")}</p>
            {nav("stack", { label: t("setup.next"), onClick: () => setStep("summary") })}
          </>
        )}

        {view && shown === "summary" && (
          <>
            {plan.isPending && <LoadingState />}
            {plan.isError && <InfoBar status="error" title={t("setup.failed")} detail={String(plan.error)} />}
            {plan.data && (
              <>
                <SettingsGroup title={t("setup.summary.title")}>
                  {plan.data.downloads.map((d) => (
                    <div key={d.item} className="flex justify-between gap-3 px-2 py-1 text-body">
                      <span>{t(`setup.items.${d.item}`)}</span>
                      <span className="text-fg-2">
                        {d.version
                          ? t(d.installed ? "setup.summary.installed" : "setup.summary.download", { version: d.version })
                          : (d.problem ?? "?")}
                      </span>
                    </div>
                  ))}
                </SettingsGroup>
                {plan.data.added.map((a) => (
                  <p key={a.item} className="text-caption text-fg-2">
                    {t("setup.summary.added", {
                      name: t(`setup.items.${a.item}`),
                      by: t(`setup.items.${a.neededBy}`),
                    })}
                  </p>
                ))}
                {plan.data.factsAdmin && (
                  <InfoBar status="info" title={t("setup.summary.adminTitle")}>
                    {t("setup.summary.admin")}
                  </InfoBar>
                )}
                {plan.data.scriptsBlocked && (
                  <InfoBar
                    status="warning"
                    title={t("setup.summary.scriptsTitle", { policy: plan.data.scriptsBlocked })}
                  >
                    {t("setup.summary.scripts", { command: SCRIPTS_COMMAND })}
                  </InfoBar>
                )}
                {needsPassword && <PasswordField p={pw} />}
              </>
            )}
            {start.isError && <InfoBar status="error" title={t("setup.failed")} detail={String(start.error)} />}
            {nav(resumed ? "welcome" : "integration", {
              label: t("setup.summary.apply"),
              disabled: !plan.data || !pw.ok || start.isPending,
              onClick: () =>
                start.mutate({ request: plan.data!.request, password: needsPassword ? pw.value : null }),
            })}
          </>
        )}

        {(shown === "progress" || shown === "import") &&
          (() => {
            const current = shown === "progress" ? job : importJob;
            const ended = !!current && !(current.status === "queued" || current.status === "running");
            return (
              <>
                <h2 className="mt-4 text-subtitle">
                  {t(shown === "progress" ? "setup.progress.title" : "setup.progress.importTitle")}
                </h2>
                {!current && <LoadingState />}
                {current && !ended && <StepProgress job={current} />}
                {current && ended && <JobEnd job={current} kind={shown === "progress" ? "setup" : "import"} />}
                {ended && (
                  <div className="mt-6 flex justify-end gap-2">
                    {current.status !== "done" && (
                      <Button
                        onClick={() => {
                          setup.refetch();
                          setStep("welcome");
                        }}
                      >
                        {t("setup.back")}
                      </Button>
                    )}
                    <Button
                      variant={current.status === "done" ? "accent" : "standard"}
                      disabled={skip.isPending}
                      onClick={() => skip.mutate()}
                    >
                      {t("setup.progress.open")}
                    </Button>
                  </div>
                )}
              </>
            );
          })()}
      </div>
    </main>
  );
}
