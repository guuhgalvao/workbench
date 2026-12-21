// "Novo projeto" (phase 13): a Laravel (the skeleton or a starter kit), a
// WordPress or a blank folder in www, with its site (<name>.test, HTTPS),
// its database (the user workbench, as in Bancos) and its .env; or (since
// 02/12/2026) an app in apps (Next.js, Expo, Vite) by its scaffolder, with
// pnpm or npm. One job of the queue. Each part in an expander; the summary
// is the plan of the core (nothing is written before "Criar"). A job that
// fails keeps what it did in tmp\staging: it is resumed or discarded here.
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getAppSettings, getState, type PackageManagerId } from "../../lib/api";
import { useFeatures } from "../../lib/features";
import type { Engine } from "../databases/api";
import {
  discardNewProject,
  getNewProjects,
  getProjects,
  type NewJournal,
  type NewKind,
  type NewKit,
  type NewRequest,
  planNewProject,
  resumeNewProject,
  startNewProject,
} from "./api";
import { getWeb } from "../web/api";
import { newStepText } from "../../lib/stages";
import { useRoot } from "../../lib/root";
import { Trans, type TextKey, useT } from "../../lib/i18n";
import { FluentIcon, G } from "../../components/FluentIcon";
import {
  EmptyState,
  Expander,
  ExpanderRow,
  InfoBar,
  PageHeader,
  SettingsCard,
  SettingsGroup,
} from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { Switch } from "../../components/ui/switch";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { ProjectCard } from "./ProjectsPage";
import { useServices } from "../../components/ServiceCard";
import type { Page } from "../../components/NavPane";

const KINDS: { id: NewKind; label: string | TextKey; description: TextKey; app?: boolean }[] = [
  { id: "laravel", label: "Laravel", description: "projects.new.kinds.laravel" },
  { id: "wordpress", label: "WordPress", description: "projects.new.kinds.wordpress" },
  { id: "blank", label: "projects.new.kinds.blankLabel", description: "projects.new.kinds.blank" },
  { id: "next", label: "Next.js", description: "projects.new.kinds.next", app: true },
  { id: "expo", label: "Expo (React Native)", description: "projects.new.kinds.expo", app: true },
  { id: "vite", label: "Vite (React, Vue, Svelte)", description: "projects.new.kinds.vite", app: true },
];

const TEMPLATES: Partial<Record<NewKind, { id: string; label: string | TextKey }[]>> = {
  vite: [
    { id: "react-ts", label: "React" },
    { id: "vue-ts", label: "Vue" },
    { id: "svelte-ts", label: "Svelte" },
  ],
  expo: [
    { id: "default", label: "projects.new.templates.default" },
    { id: "blank-typescript", label: "projects.new.templates.blank" },
    { id: "tabs", label: "projects.new.templates.tabs" },
  ],
};

const KITS: { id: NewKit | ""; label: string | TextKey }[] = [
  { id: "", label: "projects.new.kits.none" },
  { id: "react", label: "React (Inertia, shadcn/ui)" },
  { id: "vue", label: "Vue (Inertia, shadcn-vue)" },
  { id: "svelte", label: "Svelte (Inertia)" },
  { id: "livewire", label: "Livewire (Flux UI)" },
];

/** A label that is a catalog key ("projects.…") or a proper name. */
function useLabel() {
  const t = useT();
  return (l: string | TextKey) => (l.startsWith("projects.") ? t(l as TextKey) : l);
}

function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}

/** A job that failed: what it did, and resume or discard. */
function LeftJob({ j, password }: { j: NewJournal; password: string }) {
  const t = useT();
  const qc = useQueryClient();
  const resume = useMutation({
    mutationFn: () => resumeNewProject(j.request.name, password || null),
    onSettled: () => qc.invalidateQueries({ queryKey: ["new-projects"] }),
  });
  const discard = useMutation({
    mutationFn: () => discardNewProject(j.request.name),
    onSettled: () => qc.invalidateQueries({ queryKey: ["new-projects"] }),
  });
  return (
    <div className="flex flex-col gap-1">
      <SettingsCard
        icon={<FluentIcon glyph={G.badgeWarning} size={20} />}
        title={j.request.name}
        description={
          j.failed
            ? t("projects.new.left.stopped", { step: newStepText(j.failed.step), count: j.done.length })
            : t("projects.new.left.running")
        }
      >
        <Button disabled={resume.isPending} onClick={() => resume.mutate()}>
          <FluentIcon glyph={G.refresh} />
          {t("projects.new.left.retry")}
        </Button>
        <Button disabled={discard.isPending} onClick={() => discard.mutate()}>
          <FluentIcon glyph={G.delete} />
          {t("projects.new.left.discard")}
        </Button>
      </SettingsCard>
      {j.failed && (
        <InfoBar status="error" title={t("projects.new.left.wrong")} detail={j.failed.message} />
      )}
      {j.database && (
        <InfoBar
          status="info"
          title={t("projects.new.left.dbCreated", {
            name: j.database.database,
            engine: j.database.engine === "mysql" ? "MySQL" : "PostgreSQL",
          })}
        >
          {t("projects.new.left.dbKept")}
        </InfoBar>
      )}
      {(resume.isError || discard.isError) && (
        <InfoBar status="error" title={t("web.failed")} detail={String(resume.error ?? discard.error)} />
      )}
    </div>
  );
}

const managerLabel = (m: PackageManagerId) => ({ pnpm: "pnpm", npm: "npm", yarn: "Yarn", bun: "Bun" })[m];

export function NewProjectPage({ onOpen }: { onOpen: (p: Page) => void }) {
  const t = useT();
  const label = useLabel();
  const qc = useQueryClient();
  const web = useQuery({ queryKey: ["web"], queryFn: getWeb });
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const svc = useServices();
  const left = useQuery({ queryKey: ["new-projects"], queryFn: getNewProjects, refetchInterval: 5000 });
  const jobs = useJobs().filter((j) => j.kind === "new-project");
  const [open, setOpen] = useState<string | null>("kind");
  const [password, setPassword] = useState("");
  const [req, setReq] = useState<NewRequest>({
    name: "",
    kind: "laravel",
    kit: null,
    php: null,
    db: "mysql",
    node: null,
    pnpm: false,
    lang: "pt_BR",
    ignorePcntl: false,
    html: false,
    template: null,
  });
  const set = (p: Partial<NewRequest>) => setReq((r) => ({ ...r, ...p }));
  const pickKind = (kind: NewKind) => {
    const app = !!KINDS.find((k) => k.id === kind)?.app;
    set({
      kind,
      kit: null,
      template: null,
      // Apps: no database; the manager goes back to the default.
      db: app ? null : kind === "wordpress" ? "mysql" : kind === "blank" ? null : (req.db ?? "mysql"),
      manager: null,
    });
  };
  // Phase 25: the kinds and the servers of the areas in use. The sites need
  // PHP (WordPress also MySQL); the apps need Node.
  const features = useFeatures();
  const kindOn = (k: (typeof KINDS)[number]) =>
    k.app ? features.on("node") : features.on("php") && (k.id !== "wordpress" || features.on("mysql"));
  const kinds = KINDS.filter(kindOn);
  const dbOn = (e: Engine) => features.on(e);
  useEffect(() => {
    if (!features.ready) return;
    const first = kinds[0];
    if (first && !kinds.some((k) => k.id === req.kind)) pickKind(first.id);
    else if (req.db && !dbOn(req.db))
      set({ db: req.kind === "laravel" || req.kind === "blank" ? null : dbOn("mysql") ? "mysql" : null });
  }, [features.ready, features.views, req.kind, req.db]);
  // The package manager (phase 19): the one chosen here, else the default of
  // the Node page, else Automatic: pnpm, Yarn or Bun, the first installed,
  // or npm (15/12/2026; `manager::automatic` in the core).
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: getAppSettings });
  const has = (m: "pnpm" | "yarn" | "bun") => (state.data?.[m].versions.length ?? 0) > 0;
  const automatic: PackageManagerId = (["pnpm", "yarn", "bun"] as const).find(has) ?? "npm";
  const manager: PackageManagerId = req.manager ?? settings.data?.node?.packageManager ?? automatic;
  const body: NewRequest = { ...req, manager, pnpm: manager === "pnpm", sqlite: req.kind === "laravel" && !req.db };
  const debounced = useDebounced(body, 300);
  const plan = useQuery({
    queryKey: ["new-plan", debounced],
    queryFn: () => planNewProject(debounced),
    enabled: debounced.name.length > 0,
  });
  const start = useMutation({
    mutationFn: () => startNewProject(body, password || null),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["new-projects"] });
      set({ name: "" });
    },
  });
  // A job ended: the sites and the databases changed.
  const ended = jobs.filter((j) => j.status === "done").length;
  useEffect(() => {
    qc.invalidateQueries({ queryKey: ["web"] });
    qc.invalidateQueries({ queryKey: ["new-projects"] });
    qc.invalidateQueries({ queryKey: ["databases"] });
    qc.invalidateQueries({ queryKey: ["projects"] });
  }, [ended, qc]);

  // The projects the finished jobs made, with their actions (02/12/2026).
  const projects = useQuery({ queryKey: ["projects"], queryFn: getProjects, enabled: ended > 0 });
  const folders = jobs
    .filter((j) => j.status === "done" && j.outcome?.new_folder)
    .map((j) => j.outcome!.new_folder!.toLowerCase());
  const created = (projects.data ?? []).filter((x) => folders.includes(x.folder.toLowerCase()));

  const w = web.data;
  const s = state.data;
  const installed = (m: "yarn" | "bun") => (s?.[m].versions.length ?? 0) > 0;
  const nodes = (s?.node.versions ?? []).filter((v) => Number(v.version.split(".")[0]) >= 20);
  const nodeList = (s?.node.versions ?? []).map((v) => ({ name: v.name, version: v.version }));
  const running = (k: string) => svc.data?.services.some((x) => x.key === k && x.state === "running") ?? false;
  const engineRunning = req.db === "mysql" ? running("mysql") : req.db === "postgresql" ? running("postgresql") : true;
  const p = plan.data;
  const kindOf = KINDS.find((k) => k.id === req.kind);
  const isApp = !!kindOf?.app;
  const workbenchRoot = useRoot();
  const root = isApp ? `${workbenchRoot}\\apps` : (w?.roots[0]?.replace(/\//g, "\\") ?? `${workbenchRoot}\\www`);
  const templates = TEMPLATES[req.kind] ?? [];
  // The journals of the jobs that stopped (a running job has one too).
  const stopped = (left.data ?? []).filter(
    (j) =>
      j.failed ||
      !jobs.some((x) => x.version === j.request.name && (x.status === "running" || x.status === "queued")),
  );

  return (
    <>
      <PageHeader subtitle={t("projects.new.subtitle")} />
      <div className="flex flex-col gap-1 pb-10">
        <SettingsGroup title={t("projects.new.project")}>
          <SettingsCard
            icon={<FluentIcon glyph={G.folder} size={20} />}
            title={t("projects.new.name")}
            description={
              req.name ? (
                <span className="selectable text-mono">
                  {root}\{req.name}
                  {isApp ? "" : ` · ${req.name}.test`}
                </span>
              ) : isApp ? (
                t("projects.new.nameApp")
              ) : (
                t("projects.new.nameSite")
              )
            }
          >
            <input
              className="textbox w-56"
              placeholder={t("projects.new.namePlaceholder")}
              aria-label={t("projects.new.name")}
              value={req.name}
              spellCheck={false}
              onChange={(e) => set({ name: e.target.value.toLowerCase().replace(/[^a-z0-9_-]/g, "") })}
            />
          </SettingsCard>

          <Expander
            open={open === "kind"}
            onOpenChange={(o) => setOpen(o ? "kind" : null)}
            icon={<FluentIcon glyph={G.apps} size={20} />}
            title={t("projects.new.kind")}
            description={[
              kindOf ? label(kindOf.label) : null,
              req.kind === "laravel" && req.kit ? label(KITS.find((k) => k.id === req.kit)?.label ?? "") : null,
              templates.length ? label(templates.find((x) => x.id === (req.template ?? templates[0].id))?.label ?? "") : null,
              isApp ? t("projects.new.inApps") : t("projects.new.inWww"),
            ]
              .filter(Boolean)
              .join(" · ")}
          >
            <div>
              <ExpanderRow title={t("projects.new.what")} description={kindOf ? t(kindOf.description) : ""}>
                <select
                  className="textbox w-56"
                  aria-label={t("projects.new.what")}
                  value={req.kind}
                  onChange={(e) => pickKind(e.target.value as NewKind)}
                >
                  {kinds.some((k) => !k.app) && (
                    <optgroup label={t("projects.new.groupWeb")}>
                      {kinds.filter((k) => !k.app).map((k) => (
                        <option key={k.id} value={k.id}>
                          {label(k.label)}
                        </option>
                      ))}
                    </optgroup>
                  )}
                  {kinds.some((k) => k.app) && (
                    <optgroup label={t("projects.page.apps")}>
                      {kinds.filter((k) => k.app).map((k) => (
                        <option key={k.id} value={k.id}>
                          {k.label}
                        </option>
                      ))}
                    </optgroup>
                  )}
                </select>
              </ExpanderRow>
              {templates.length > 0 && (
                <ExpanderRow title={t("projects.new.template")} description={t("projects.new.templateDescription")}>
                  <select
                    className="textbox w-64"
                    aria-label={t("projects.new.template")}
                    value={req.template ?? templates[0].id}
                    onChange={(e) => set({ template: e.target.value })}
                  >
                    {templates.map((x) => (
                      <option key={x.id} value={x.id}>
                        {label(x.label)}
                      </option>
                    ))}
                  </select>
                </ExpanderRow>
              )}
              {req.kind === "laravel" && (
                <>
                  <ExpanderRow
                    title="Starter kit"
                    description={t("projects.new.kitDescription")}
                  >
                    <select
                      className="textbox w-64"
                      aria-label="Starter kit"
                      value={req.kit ?? ""}
                      onChange={(e) => set({ kit: (e.target.value || null) as NewKit | null })}
                    >
                      {KITS.map((k) => (
                        <option key={k.id} value={k.id}>
                          {label(k.label)}
                        </option>
                      ))}
                    </select>
                  </ExpanderRow>
                  <ExpanderRow
                    title={t("projects.new.pcntl")}
                    description={t("projects.new.pcntlDescription")}
                  >
                    <Switch
                      checked={req.ignorePcntl}
                      onCheckedChange={(v) => set({ ignorePcntl: v })}
                      aria-label={t("projects.new.pcntl")}
                    />
                  </ExpanderRow>
                </>
              )}
              {req.kind === "wordpress" && (
                <ExpanderRow title={t("projects.new.lang")} description={t("projects.new.langDescription")}>
                  <select className="textbox w-40" aria-label={t("projects.new.lang")} value={req.lang ?? "pt_BR"} onChange={(e) => set({ lang: e.target.value })}>
                    <option value="pt_BR">Português (Brasil)</option>
                    <option value="en_US">English (US)</option>
                  </select>
                </ExpanderRow>
              )}
              {req.kind === "blank" && (
                <ExpanderRow title={t("projects.new.html")} description={t("projects.new.htmlDescription")}>
                  <Switch checked={req.html} onCheckedChange={(v) => set({ html: v })} aria-label={t("projects.new.html")} />
                </ExpanderRow>
              )}
            </div>
          </Expander>

          {!isApp && (
          <Expander
            open={open === "php"}
            onOpenChange={(o) => setOpen(o ? "php" : null)}
            icon={<FluentIcon glyph={G.code} size={20} />}
            title="PHP"
            description={
              req.php
                ? t("projects.new.phpKept", { php: req.php })
                : t("web.sites.php.activeOption", { php: w?.activePhp ?? t("web.sites.php.none") })
            }
          >
            <ExpanderRow title={t("web.sites.php.title")} description={t("projects.new.phpDescription")}>
              <select className="textbox w-56" aria-label={t("web.sites.php.title")} value={req.php ?? ""} onChange={(e) => set({ php: e.target.value || null })}>
                <option value="">
                  {t("web.sites.php.activeOption", { php: w?.activePhp ?? t("web.sites.php.none") })}
                </option>
                {w?.phpLines.map((l) => (
                  <option key={l.line} value={l.line}>
                    PHP {l.line} ({l.version})
                  </option>
                ))}
              </select>
            </ExpanderRow>
          </Expander>
          )}

          {!isApp && (
          <Expander
            open={open === "db"}
            onOpenChange={(o) => setOpen(o ? "db" : null)}
            icon={<FluentIcon glyph={G.disk} size={20} />}
            title={t("projects.new.db")}
            description={
              req.db
                ? [
                    req.db === "mysql" ? "MySQL" : "PostgreSQL",
                    p?.database ?? t("projects.new.dbNamePlaceholder"),
                    t("projects.new.dbUser"),
                    engineRunning ? null : t("projects.new.dbStopped"),
                  ]
                    .filter(Boolean)
                    .join(" · ")
                : req.kind === "laravel"
                  ? t("projects.new.dbSqlite")
                  : t("projects.page.none")
            }
          >
            <div>
              <ExpanderRow
                title={t("projects.new.server")}
                description={t("projects.new.serverDescription")}
              >
                <select
                  className="textbox w-48"
                  aria-label={t("projects.new.server")}
                  value={req.db ?? (req.kind === "laravel" ? "sqlite" : "")}
                  onChange={(e) => {
                    const v = e.target.value;
                    set({ db: v === "" || v === "sqlite" ? null : (v as Engine) });
                  }}
                >
                  {req.kind === "laravel" && <option value="sqlite">{t("projects.new.sqlite")}</option>}
                  {req.kind === "blank" && <option value="">{t("projects.page.none")}</option>}
                  {dbOn("mysql") && <option value="mysql">MySQL</option>}
                  {req.kind !== "wordpress" && dbOn("postgresql") && <option value="postgresql">PostgreSQL</option>}
                </select>
              </ExpanderRow>
              {req.db && (
                <ExpanderRow
                  title={t("projects.new.password", { user: req.db === "mysql" ? "root" : "postgres" })}
                  description={t("projects.new.passwordDescription")}
                >
                  <input
                    type="password"
                    aria-label={t("projects.new.password", { user: req.db === "mysql" ? "root" : "postgres" })}
                    className="textbox w-48"
                    value={password}
                    autoComplete="off"
                    onChange={(e) => setPassword(e.target.value)}
                  />
                </ExpanderRow>
              )}
              {req.db && !engineRunning && (
                <div className="px-4 pb-3">
                  <InfoBar status="warning" title={t("projects.new.stoppedTitle")}>
                    {t("projects.new.stoppedText")}{" "}
                    <Button onClick={() => onOpen("services")}>{t("projects.new.openDashboard")}</Button>
                  </InfoBar>
                </div>
              )}
            </div>
          </Expander>
          )}

          {((req.kind === "laravel" && req.kit) || isApp) && (
            <Expander
              open={open === "front"}
              onOpenChange={(o) => setOpen(o ? "front" : null)}
              icon={<FluentIcon glyph={G.library} size={20} />}
              title="Front"
              description={[
                `Node ${req.node ?? nodes[0]?.version ?? t("projects.new.nodeNone")}`,
                managerLabel(manager),
                t("projects.new.writesNvmrc"),
              ].join(" · ")}
            >
              <div>
                <ExpanderRow title="Node" description={t("projects.new.nodeDescription")}>
                  <select className="textbox w-48" aria-label="Node" value={req.node ?? ""} onChange={(e) => set({ node: e.target.value || null })}>
                    <option value="">
                      {t("projects.new.nodeNewest", { version: nodes[0]?.version ?? t("web.sites.php.none") })}
                    </option>
                    {nodes.map((n) => (
                      <option key={n.name} value={n.version}>
                        Node {n.version}
                      </option>
                    ))}
                  </select>
                </ExpanderRow>
                <ExpanderRow
                  title={t("projects.new.manager")}
                  description={t(isApp ? "projects.new.managerApp" : "projects.new.managerKit")}
                >
                  <select
                    className="textbox w-40"
                    aria-label={t("projects.new.manager")}
                    value={manager}
                    onChange={(e) => set({ manager: e.target.value as PackageManagerId })}
                  >
                    {(["pnpm", "npm", "yarn", "bun"] as const)
                      .filter((m) => m === manager || m === "pnpm" || m === "npm" || installed(m))
                      .map((m) => (
                        <option key={m} value={m}>
                          {managerLabel(m)}
                        </option>
                      ))}
                  </select>
                </ExpanderRow>
              </div>
            </Expander>
          )}
        </SettingsGroup>

        <SettingsGroup title={t("projects.new.summary")}>
          {!req.name && (
            <EmptyState
              glyph={G.info}
              title={t("projects.new.giveName")}
              description={t("projects.new.giveNameDescription")}
            />
          )}
          {req.name && plan.isError && (
            <InfoBar status="error" title={t("projects.new.planFailed")} detail={String(plan.error)} />
          )}
          {req.name && p && (
            <>
              <SettingsCard
                icon={<FluentIcon glyph={G.check} size={20} />}
                title={<span className="selectable text-mono">{p.url || p.folder}</span>}
                description={
                  <>
                    {p.steps.map((x) => newStepText(x)).join(" → ")}
                    {p.package && <> · {p.package}</>}
                    {p.command && (
                      <>
                        <br />
                        <span className="selectable text-mono">{p.command}</span>
                      </>
                    )}
                  </>
                }
              >
                <Button
                  variant="accent"
                  disabled={p.problems.length > 0 || !engineRunning || start.isPending || plan.isFetching}
                  onClick={() => start.mutate()}
                >
                  <FluentIcon glyph={G.add} />
                  {t("projects.new.create")}
                </Button>
              </SettingsCard>
              {p.env.length > 0 && (
                <SettingsCard
                  title=".env"
                  description={
                    <span className="selectable text-mono">
                      {p.env.map(([k, v]) => `${k}=${v}`).join(" · ")}
                      {p.request.db ? ` · ${t("projects.new.envDb")}` : ""}
                    </span>
                  }
                />
              )}
              {p.problems.length > 0 && (
                <InfoBar status="warning" title={t("projects.new.notYet")}>
                  {p.problems.join("; ")}.
                </InfoBar>
              )}
            </>
          )}
          {start.isError && (
            <InfoBar status="error" title={t("projects.delete.startFailed")} detail={String(start.error)} />
          )}
        </SettingsGroup>

        <JobsGroup jobs={jobs} />

        {created.length > 0 && (
          <SettingsGroup title={t("projects.new.created")}>
            {created.map((c) => (
              <ProjectCard key={c.folder} p={c} nodes={nodeList} defaultOpen />
            ))}
            <p className="px-1 text-caption text-fg-2">
              <Trans
                text={t("projects.new.allProjects")}
                components={{ link: <button className="underline" onClick={() => onOpen("projects")} /> }}
              />
            </p>
          </SettingsGroup>
        )}

        {stopped.length > 0 && (
          <SettingsGroup title={t("projects.new.stoppedJobs")}>
            {stopped.map((j) => (
              <LeftJob key={j.request.name} j={j} password={password} />
            ))}
          </SettingsGroup>
        )}
      </div>
    </>
  );
}
