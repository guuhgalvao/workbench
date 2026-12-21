// "Projetos" (02/12/2026): every project of www (the sites) and of apps
// (front ends, mobile apps), with what its files say: the kind and the
// version, the site, the Node, the package manager and the dev command,
// the database of the .env (never a password) and git. Each project is a
// closed expander; a search filters the list.
import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { copyText, getState, installToolVersion, useToolVersion } from "../../lib/api";
import {
  getProjects,
  openProjectCode,
  openProjectFolder,
  openProjectTerminal,
  type Project,
  type ProjectIssue,
  runProjectCompose,
  runProjectDev,
  setProjectNode,
} from "./api";
import { openSite, openSiteTerminal } from "../web/api";
import { formatDateTime } from "../../lib/format";
import { useFeatures } from "../../lib/features";
import { useRoot } from "../../lib/root";
import { getT, Trans, useT } from "../../lib/i18n";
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
import { CommandBar } from "../../components/settings/CommandBar";
import { MoreMenu, useRowMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { Confirm } from "../../components/VersionDialogs";
import { DeleteJobs, DeleteProjectDialog } from "./DeleteProjectDialog";
import { PinDialog } from "./PinDialog";
import type { Page } from "../../components/NavPane";

const KIND: Record<string, string> = {
  laravel: "Laravel",
  wordpress: "WordPress",
  next: "Next.js",
  expo: "Expo",
  nuxt: "Nuxt",
  astro: "Astro",
  "vite-react": "Vite + React",
  "vite-vue": "Vite + Vue",
  "vite-svelte": "Vite + Svelte",
  vite: "Vite",
  node: "Node",
  django: "Django",
  python: "Python",
  java: "Java",
  php: "PHP",
};

const GLYPH: Record<string, string> = {
  laravel: G.code,
  wordpress: G.globe,
  expo: G.devTools,
  django: G.devTools,
  python: G.devTools,
  java: G.devTools,
  static: G.folder,
};

function kindText(p: Project) {
  const k = p.kind === "static" ? getT()("projects.kind.static") : (KIND[p.kind] ?? p.kind);
  return p.version ? `${k} ${p.version}` : k;
}

function when(secs: number | null) {
  return secs ? formatDateTime(secs * 1000) : null;
}

/** An issue, with what to do (02/12/2026). */
export function issueText(i: ProjectIssue): string {
  const t = getT();
  const [a, b, c] = i.detail.split("|");
  switch (i.code) {
    case "git-changes":
      return t("projects.issue.gitChanges", { count: Number(a) || 0, branch: b });
    case "node-missing":
      return t("projects.issue.nodeMissing", { wants: a, file: b });
    case "node-not-understood":
      return t("projects.issue.nodeNotUnderstood", { wants: a, file: b });
    case "lockfiles-multiple":
      return t("projects.issue.lockfilesMultiple", { files: i.detail });
    case "yarn-version-missing":
      return t("projects.issue.yarnVersionMissing", { version: i.detail });
    case "yarn-missing":
      return t("projects.issue.yarnMissing");
    case "bun-missing":
      return t("projects.issue.bunMissing");
    case "deno-missing":
      return t("projects.issue.denoMissing");
    case "python-missing":
      return t("projects.issue.pythonMissing", { wants: a, file: b });
    case "python-not-understood":
      return t("projects.issue.pythonNotUnderstood", { wants: a, file: b });
    case "venv-on-current":
      return t("projects.issue.venvOnCurrent", { venv: a });
    case "venv-on-patch":
      return t("projects.issue.venvOnPatch", { venv: a, dir: b });
    case "venv-broken":
      return t("projects.issue.venvBroken", { venv: a, dir: b });
    case "java-missing":
      return t("projects.issue.javaMissing", { wants: a, file: b });
    case "java-not-active":
      return t("projects.issue.javaNotActive", { wants: a, active: b, file: c });
    case "java-not-understood":
      return t("projects.issue.javaNotUnderstood", { wants: a, file: b });
    case "java-gradle-incompatible":
      return t("projects.issue.javaGradle", { gradle: a, version: b });
    case "site-root-missing":
      return t("projects.issue.siteRootMissing");
    case "site-php-missing":
      return t("projects.issue.sitePhpMissing", { php: a });
    case "site-domain-duplicate":
      return t("projects.issue.siteDomainDuplicate", { domain: a, other: b });
    case "site-bad-name":
      return t("projects.issue.siteBadName");
    case "php-missing":
      return t("projects.issue.phpMissing", { wants: a, file: b });
    case "bun-version-missing":
      return t("projects.issue.bunVersionMissing", { wants: a, file: b });
    case "deno-version-missing":
      return t("projects.issue.denoVersionMissing", { wants: a, file: b });
    case "workbench-json-invalid":
      return t("projects.issue.pinInvalid", { file: a });
    case "workbench-json-outside-range": {
      const [tool, version, range, file] = i.detail.split("|");
      return t("projects.issue.pinOutside", { tool, version, range, file });
    }
    case "workbench-json-differs": {
      const [tool, version, wants, file] = i.detail.split("|");
      return t("projects.issue.pinDiffers", { tool, version, wants, file });
    }
    case "site-php-workbench-json":
      return t("projects.issue.sitePin", { wants: a });
  }
}

/** What only informs; the rest are problems. */
const NOTES = ["git-changes", "workbench-json-differs", "site-php-workbench-json"];
export const isProblem = (i: ProjectIssue) => !NOTES.includes(i.code);

/** `PHP`, `Bun` and `Deno`: the tags and rows of phase 22 (Node, Python and
 * Java have their own). */
const ASKED = { php: "PHP", bun: "Bun", deno: "Deno" } as const;
const asked = (p: Project) =>
  p.versions.flatMap((e) =>
    e.runtime in ASKED && e.source !== "site"
      ? [{ ...e, label: ASKED[e.runtime as keyof typeof ASKED], name: e.file.split("\\").pop() ?? e.file }]
      : [],
  );

export function ProjectCard({
  p,
  nodes,
  defaultOpen = false,
}: {
  p: Project;
  nodes: { name: string; version: string }[];
  defaultOpen?: boolean;
}) {
  const t = useT();
  const qc = useQueryClient();
  const [open, setOpen] = useState(defaultOpen);
  const [nodeAsk, setNodeAsk] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [pinning, setPinning] = useState(false);
  const act = useMutation({ mutationFn: (f: () => Promise<unknown>) => f() });
  const node = useMutation({
    mutationFn: (v: string) => setProjectNode(p.folder, v),
    onSuccess: () => {
      setNodeAsk(null);
      qc.invalidateQueries({ queryKey: ["projects"] });
    },
  });
  const menu = useRowMenu();
  const clisOn = useFeatures().on("clis");
  const pythonOnly = !p.devCommand && !!p.python && (p.kind === "python" || p.kind === "django");
  /** The line to install or use for a Java issue (`17+` asks the 17). */
  const javaLine = p.java?.wants?.replace("+", "");
  const javaItems: MenuItem[] = p.issues.flatMap((i): MenuItem[] => {
    if (i.code === "java-missing" && javaLine)
      return [
        {
          label: t("projects.card.javaInstall", { line: javaLine }),
          glyph: G.download,
          onSelect: () => act.mutate(() => installToolVersion("java", javaLine)),
        },
      ];
    const name = p.java?.installedName;
    if (i.code === "java-not-active" && name)
      return [
        {
          label: t("projects.card.javaUse", { version: p.java?.installed ?? "" }),
          glyph: G.sync,
          onSelect: () =>
            act.mutate(async () => {
              qc.setQueryData(["state"], await useToolVersion("java", name));
              await qc.invalidateQueries({ queryKey: ["projects"] });
            }),
        },
      ];
    return [];
  });
  // One main action on the row: open, on a site; otherwise run (or the
  // terminal of a Python project). The rest is in the "…", Excluir last.
  const items: MenuItem[] = [
    ...(p.site && p.devCommand
      ? [{ label: t("projects.card.run"), glyph: G.play, onSelect: () => act.mutate(() => runProjectDev(p.folder)) }]
      : []),
    ...(p.site && pythonOnly
      ? [{ label: t("projects.card.terminal"), glyph: G.terminal, onSelect: () => act.mutate(() => runProjectDev(p.folder)) }]
      : []),
    { label: t("projects.card.code"), glyph: G.code, onSelect: () => act.mutate(() => openProjectCode(p.folder)) },
    { label: t("web.sites.openFolder"), glyph: G.folder, onSelect: () => act.mutate(() => openProjectFolder(p.folder)) },
    ...javaItems,
    { label: t("projects.card.pin"), glyph: G.sliders, onSelect: () => setPinning(true) },
    {
      label: p.site ? t("web.sites.terminal") : t("projects.card.terminalNode"),
      glyph: G.terminal,
      onSelect: () =>
        act.mutate(() =>
          p.site ? openSiteTerminal(p.site.name) : openProjectTerminal(p.folder, p.node?.installedName ?? null),
        ),
    },
    ...(p.devCommand
      ? [{ label: t("projects.card.copyCommand"), glyph: G.copy, onSelect: () => act.mutate(() => copyText(p.devCommand!)) }]
      : []),
    // Compose (phase 25): only up and stop, in a terminal; never down.
    ...(p.compose && clisOn
      ? [
          {
            label: t("projects.card.composeUp"),
            glyph: G.play,
            onSelect: () => act.mutate(() => runProjectCompose(p.folder, true)),
          },
          {
            label: t("projects.card.composeStop"),
            glyph: G.stop,
            onSelect: () => act.mutate(() => runProjectCompose(p.folder, false)),
          },
        ]
      : []),
    { label: t("web.sites.delete.title"), glyph: G.delete, danger: true, onSelect: () => setDeleting(true) },
  ];
  const facts = [
    p.site ? p.site.url.replace(/\/$/, "") : null,
    p.python?.installed ? `Python ${p.python.installed}` : null,
    p.python?.venvs.length ? p.python.venvs.map((v) => v.dir.split("\\").pop()).join(", ") : null,
    p.git
      ? p.git.changed
        ? `${p.git.branch} · ${t("projects.card.changed", { count: p.git.changed })}`
        : p.git.branch
      : null,
    p.compose && clisOn ? p.compose : null,
    when(p.modified),
  ].filter(Boolean);
  const majors = [...new Set(nodes.map((n) => n.version.split(".")[0]))];
  return (
    <div className="flex flex-col gap-1" onContextMenu={menu.onContextMenu}>
    <Expander
      open={open}
      onOpenChange={setOpen}
      icon={<FluentIcon glyph={GLYPH[p.kind] ?? G.apps} size={20} />}
      title={
        <span className="flex items-center gap-2">
          {p.name}
          <span className="text-caption text-fg-3">{kindText(p)}</span>
          {p.java?.wants && (
            <span className="rounded-control border border-card-stroke px-1.5 text-caption text-fg-2">
              JDK {p.java.wants}
            </span>
          )}
          {asked(p).map((e) => (
            <span key={e.runtime} className="rounded-control border border-card-stroke px-1.5 text-caption text-fg-2">
              {e.label} {e.version ?? e.raw} · {e.name}
            </span>
          ))}
          {p.issues.length > 0 && (
            <span title={p.issues.map(issueText).join("\n")} className="inline-flex">
              <StatusIcon status={p.issues.some(isProblem) ? "warning" : "info"} size={12} />
            </span>
          )}
        </span>
      }
      description={facts.join(" · ")}
      actions={
        <>
          {p.devCommand && !p.site && (
            <Button
              title={t("projects.card.runTitle", { command: p.devCommand })}
              onClick={() => act.mutate(() => runProjectDev(p.folder))}
            >
              <FluentIcon glyph={G.play} />
              {t("projects.card.run")}
            </Button>
          )}
          {pythonOnly && !p.site && (
            <Button
              title={t("projects.card.pythonTerminalTitle")}
              onClick={() => act.mutate(() => runProjectDev(p.folder))}
            >
              <FluentIcon glyph={G.terminal} />
              {t("projects.card.terminal")}
            </Button>
          )}
          {p.site && (
            <Button title={p.site.url} onClick={() => act.mutate(() => openSite(p.site!.name))}>
              <FluentIcon glyph={G.globe} />
              {t("web.sites.open")}
            </Button>
          )}
          <MoreMenu items={items} menu={menu} />
        </>
      }
    >
      <div>
        {act.isError && (
          <div className="px-4 pt-3">
            <InfoBar status="error" title={t("web.failed")} detail={String(act.error)} />
          </div>
        )}
        {p.issues.length > 0 && (
          <ExpanderRow
            title={
              <span className="flex items-center gap-2">
                <StatusIcon status={p.issues.some(isProblem) ? "warning" : "info"} size={12} />
                {t("projects.card.issues")}
              </span>
            }
            description={
              <ul className="flex flex-col gap-0.5">
                {p.issues.map((i) => (
                  <li key={i.code}>{issueText(i)}</li>
                ))}
              </ul>
            }
          />
        )}
        <ExpanderRow
          title={t("projects.card.folder")}
          description={<span className="selectable text-mono">{p.folder}</span>}
        />
        {p.site && (
          <ExpanderRow
            title={t("projects.card.site")}
            description={`${p.site.url}${p.site.php ? ` · PHP ${p.site.php}` : ""}. ${t("projects.card.siteMore")}`}
          />
        )}
        {p.database && <ExpanderRow title={t("projects.card.database")} description={p.database} />}
        {p.java?.wants && (
          <ExpanderRow
            title="Java"
            description={[
              t("projects.card.nodeWants", { wants: p.java.wants, file: p.java.file ?? "" }),
              p.java.source === "react-native" || p.java.source === "agp" ? t("projects.card.javaInferred") : null,
              p.java.installed
                ? t("projects.card.javaFits", { version: p.java.installed })
                : t("projects.card.nodeNone"),
              p.java.gradle ? `Gradle ${p.java.gradle}` : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          />
        )}
        {asked(p).map((e) => (
          <ExpanderRow
            key={e.runtime}
            title={e.label}
            description={[
              t("projects.card.nodeWants", { wants: e.raw, file: e.name }),
              e.version ? t("projects.card.uses", { tool: e.label, version: e.version }) : t("projects.card.nodeNone"),
            ].join(" · ")}
          />
        ))}
        <ExpanderRow
          title="Node"
          description={
            p.node
              ? `${t("projects.card.nodeWants", { wants: p.node.wants, file: p.node.file })} · ${
                  p.node.installed
                    ? t("projects.card.nodeUses", { version: p.node.installed })
                    : t("projects.card.nodeNone")
                }`
              : t("projects.card.nodeUnknown")
          }
        >
          <select
            className="textbox w-40"
            value=""
            onChange={(e) => e.target.value && setNodeAsk(e.target.value)}
            aria-label={t("projects.card.nvmrcLabel")}
          >
            <option value="">{t("projects.card.nvmrcOption")}</option>
            {majors.map((m) => (
              <option key={m} value={m}>
                Node {m}
              </option>
            ))}
          </select>
        </ExpanderRow>
        {(p.devCommand || p.scripts.length > 0) && (
          <ExpanderRow
            title={t("projects.card.dev")}
            description={[
              p.packageManager ? t("projects.card.packages", { manager: p.packageManager }) : null,
              p.scripts.length > 0 ? t("projects.card.scripts", { list: p.scripts.join(", ") }) : null,
            ]
              .filter(Boolean)
              .join(" ")}
          >
            {p.devCommand && <span className="selectable text-mono text-caption">{p.devCommand}</span>}
          </ExpanderRow>
        )}
      </div>
      <DeleteProjectDialog
        target={deleting ? { folder: p.folder, name: p.name } : null}
        onClose={() => setDeleting(false)}
      />
      <PinDialog project={pinning ? p : null} onClose={() => setPinning(false)} />
      <Confirm
        open={nodeAsk !== null}
        onClose={() => setNodeAsk(null)}
        title={t("projects.nvmrc.title", { name: p.name })}
        description={[
          t("projects.nvmrc.description", { path: `${p.folder}\\.nvmrc`, version: nodeAsk ?? "" }),
          p.node?.file === ".nvmrc" ? t("projects.nvmrc.today", { wants: p.node.wants }) : null,
        ]
          .filter(Boolean)
          .join(" ")}
        confirm={t("projects.nvmrc.confirm")}
        canConfirm
        busy={node.isPending}
        done={false}
        onConfirm={() => nodeAsk && node.mutate(nodeAsk)}
      >
        {node.isError && (
          <InfoBar status="error" title={t("projects.nvmrc.failed")} detail={String(node.error)} />
        )}
      </Confirm>
    </Expander>
    </div>
  );
}

export function ProjectsPage({ onOpen }: { onOpen: (p: Page) => void }) {
  const t = useT();
  const root = useRoot();
  const projects = useQuery({ queryKey: ["projects"], queryFn: getProjects, staleTime: 30_000 });
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const [q, setQ] = useState("");
  const list = useMemo(() => {
    const term = q.trim().toLowerCase();
    return (projects.data ?? []).filter(
      (p) => !term || p.name.toLowerCase().includes(term) || kindText(p).toLowerCase().includes(term),
    );
  }, [projects.data, q]);
  const nodes = (state.data?.node.versions ?? []).map((v) => ({ name: v.name, version: v.version }));
  const www = list.filter((p) => p.location === "www");
  const apps = list.filter((p) => p.location === "apps");
  const refresh = t("projects.page.refresh");
  return (
    <>
      <PageHeader
        subtitle={
          projects.data
            ? t("projects.page.subtitle", {
                www: projects.data.filter((p) => p.location === "www").length,
                apps: projects.data.filter((p) => p.location === "apps").length,
              })
            : t("common.states.loading")
        }
        commands={
          <CommandBar
            primary={[
              { label: t("common.pages.newProject.title"), glyph: G.add, accent: true, onClick: () => onOpen("new-project") },
              { label: refresh, glyph: G.refresh, disabled: projects.isFetching, onClick: () => projects.refetch() },
            ]}
          />
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {projects.isError && (
          <InfoBar status="error" title={t("projects.page.readFailed")} detail={String(projects.error)} />
        )}
        <SettingsCard
          icon={<FluentIcon glyph={G.search} size={20} />}
          title={t("web.sites.search.title")}
          description={t("projects.page.searchDescription")}
        >
          <input
            type="search"
            className="textbox w-64"
            placeholder={t("projects.page.searchPlaceholder")}
            aria-label={t("web.sites.search.title")}
            value={q}
            spellCheck={false}
            onChange={(e) => setQ(e.target.value)}
          />
        </SettingsCard>
        <DeleteJobs />
        <SettingsGroup title={t("projects.page.apps")}>
          {projects.data && apps.length === 0 && (
            <EmptyState glyph={G.apps} title={t("projects.page.none")} description={t("projects.page.appsEmpty", { root })} />
          )}
          {apps.map((p) => (
            <ProjectCard key={p.folder} p={p} nodes={nodes} />
          ))}
        </SettingsGroup>
        <SettingsGroup title={t("projects.page.sites")}>
          {projects.data && www.length === 0 && (
            <EmptyState glyph={G.globe} title={t("projects.page.none")} description={t("projects.page.sitesEmpty")} />
          )}
          {www.map((p) => (
            <ProjectCard key={p.folder} p={p} nodes={nodes} />
          ))}
        </SettingsGroup>
        <p className="px-1 text-caption text-fg-2">
          <Trans
            text={t("projects.page.space")}
            components={{ link: <button className="underline" onClick={() => onOpen("cleanup")} /> }}
          />
        </p>
      </div>
    </>
  );
}
