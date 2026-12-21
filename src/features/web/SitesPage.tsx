// Sites screen (phase 9): the sites of etc\sites.json (each folder of the
// roots is <folder>.test; manual sites point to any folder), with the PHP of
// each one, HTTPS, the domains and the extra rules. Every change is planned
// first (the diff of sites.json and of etc\nginx, with nginx -t), and only
// then applied: the PHP groups follow and Nginx reloads without stopping.
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  applySiteChange,
  type ChangePlan,
  checkSites,
  getSiteIcons,
  getWeb,
  openNginxFile,
  openSite,
  openSiteFolder,
  openSiteTerminal,
  planSiteChange,
  type ShareStatus,
  type Site,
  type SiteChange,
  type SiteCheck,
  type SiteEdit,
  type SiteProblem,
  type WebView,
} from "./api";
import { ShareRow, SharedNow, TunnelExpander, useShareAction, useShares } from "./ShareParts";
import { useFeatures } from "../../lib/features";
import { formatDate } from "../../lib/format";
import { getT, useT } from "../../lib/i18n";
import { useNavigation } from "../../lib/navigation";
import { cn } from "../../lib/utils";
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
import { Switch } from "../../components/ui/switch";
import { Confirm, List, Loading } from "../../components/VersionDialogs";
import { ToolPending } from "../../components/ToolParts";
import { useServices } from "../../components/ServiceCard";
import { dnsServes, useDns } from "./DnsParts";
import { DeleteJobs, DeleteProjectDialog } from "../projects/DeleteProjectDialog";

export function useWeb() {
  return useQuery({ queryKey: ["web"], queryFn: getWeb, refetchInterval: 15000 });
}

export function problemText(p: SiteProblem): string {
  const t = getT();
  switch (p.code) {
    case "root-missing":
      return t("web.sites.problem.rootMissing");
    case "php-missing":
      return t("web.sites.problem.phpMissing", { php: p.php });
    case "domain-duplicate":
      return t("web.sites.problem.domainDuplicate", { domain: p.domain, other: p.other });
    case "bad-name":
      return t("web.sites.problem.badName");
  }
}

function phpText(s: Site): string {
  const t = getT();
  if (!s.php) return t("web.sites.php.notInstalled", { php: s.phpChoice });
  return s.phpChoice === "active" ? t("web.sites.php.active", { php: s.php.version }) : `PHP ${s.php.version}`;
}

/** The unified diff of sites.json and the files of etc\nginx that change. */
function PlanView({ p }: { p: ChangePlan }) {
  const t = useT();
  return (
    <div className="flex flex-col gap-2 text-body">
      {p.sitesDiff ? (
        <>
          <p>etc\sites.json:</p>
          <pre className="selectable max-h-[220px] overflow-auto rounded-control border border-card-stroke bg-card-secondary px-3 py-1 text-mono text-caption whitespace-pre">
            {p.sitesDiff.split("\n").map((l, i) => (
              <div
                key={i}
                className={cn(l.startsWith("+") && "text-success", l.startsWith("-") && "text-critical")}
              >
                {l || " "}
              </div>
            ))}
          </pre>
        </>
      ) : (
        <p className="text-fg-2">{t("web.sites.plan.sitesSame")}</p>
      )}
      <List
        title={t("web.sites.plan.files")}
        items={p.files.map((f) => `${f.kind === "added" ? "+" : f.kind === "removed" ? "−" : "~"} ${f.path}`)}
      />
      <List title={t("web.sites.plan.notes")} items={p.notes} />
      {p.withoutCert.length > 0 && (
        <p className="text-caption text-fg-2">{t("web.sites.plan.withoutCert", { list: p.withoutCert.join(", ") })}</p>
      )}
      {p.test.tested ? (
        <InfoBar
          status={p.test.ok ? "ok" : "error"}
          title={p.test.ok ? t("web.nginx.testOk") : t("web.sites.plan.testFailed")}
          detail={p.test.output}
        />
      ) : (
        <InfoBar status="info" title={t("web.sites.plan.untested")}>
          {t("web.sites.plan.untestedText")}
        </InfoBar>
      )}
    </div>
  );
}

/** Plans `change`, shows the plan, and applies it on "Aplicar". */
function ChangeDialog({
  change,
  title,
  onClose,
}: {
  change: SiteChange | null;
  title: string;
  onClose: () => void;
}) {
  const t = useT();
  const qc = useQueryClient();
  const plan = useQuery({
    queryKey: ["site-plan", change],
    queryFn: () => planSiteChange(change!),
    enabled: change !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: applySiteChange,
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["web"] });
      qc.invalidateQueries({ queryKey: ["services"] });
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
    },
  });
  const p = plan.data;
  return (
    <Confirm
      open={change !== null}
      onClose={() => {
        apply.reset();
        onClose();
      }}
      title={title}
      description={t("web.sites.change.description")}
      confirm={t("web.sites.change.confirm")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!p && (p.test.ok || !p.test.tested)}
      busy={apply.isPending}
      done={apply.isSuccess}
    >
      <Loading q={plan} what={t("web.sites.change.planning")} />
      {p && !apply.isSuccess && <PlanView p={p} />}
      {apply.isError && (
        <InfoBar status="error" title={t("web.sites.change.failed")} detail={String(apply.error)} />
      )}
      {apply.isSuccess && (
        <InfoBar status="ok" title={t("web.sites.change.done")}>
          {apply.data.lines.length ? apply.data.lines.join(" ") : t("web.sites.change.nothingElse")}
        </InfoBar>
      )}
    </Confirm>
  );
}

function TextSetting({
  title,
  description,
  value,
  placeholder,
  onSave,
  width = "w-72",
}: {
  title: string;
  description: string;
  value: string;
  placeholder?: string;
  onSave: (v: string) => void;
  width?: string;
}) {
  const t = useT();
  const [v, setV] = useState(value);
  return (
    <ExpanderRow title={title} description={description}>
      <input
        className={cn("textbox", width)}
        value={v}
        placeholder={placeholder}
        aria-label={title}
        spellCheck={false}
        onChange={(e) => setV(e.target.value)}
      />
      <Button disabled={v === value} onClick={() => onSave(v)}>
        {t("web.sites.save")}
      </Button>
    </ExpanderRow>
  );
}

function SiteCard({
  s,
  w,
  icon,
  running,
  check,
  onChange,
  shared,
  sharing,
  onShare,
  onStopShare,
  onDelete,
}: {
  s: Site;
  w: WebView;
  /** The favicon of the site (a `data:` URL); the globe when it has none. */
  icon?: string;
  running: boolean;
  check?: SiteCheck;
  onChange: (c: SiteChange, title: string) => void;
  /** Phase 13: the share of this site, when shared. */
  shared?: ShareStatus;
  /** The share of this site is starting. */
  sharing: boolean;
  onShare: (mail: string[]) => void;
  onStopShare: () => void;
  /** The site is a folder of a root: "Excluir o projeto". */
  onDelete: () => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  // A favicon the WebView cannot decode falls back to the globe.
  const [badIcon, setBadIcon] = useState<string>();
  const act = useMutation({ mutationFn: (f: () => Promise<unknown>) => f() });
  const cert = w.ssl.sites.find((c) => c.name === s.name);
  const certOk = cert?.state === "ok" || cert?.state === "expiring";
  const domain = s.domains[0] ?? s.name;
  const set = (edit: SiteEdit, what: string) =>
    onChange({ kind: "set", name: s.name, edit }, t("web.sites.change.title", { site: domain, what }));
  const hasProblem = s.problems.length > 0;
  const mismatch = check && !check.ok;
  const startNginx = t("web.share.startNginx");
  // Phase 25: with Share off, no offer to share (nor to install cloudflared).
  const shareOn = useFeatures().on("share") || !!shared;
  const menu = useRowMenu();
  // One main action on the row (Abrir); the rest is in the "…", the ones that
  // remove something last.
  const items: MenuItem[] = [
    ...(!shareOn
      ? []
      : shared
        ? [{ label: t("web.sites.stopShare"), glyph: G.share, onSelect: onStopShare }]
        : [{ label: sharing ? t("web.sites.sharing") : t("web.share.title"), glyph: G.share, disabled: !running || sharing, onSelect: () => onShare([]) }]),
    { label: t("web.sites.openFolder"), glyph: G.folder, onSelect: () => act.mutate(() => openSiteFolder(s.name)) },
    { label: t("web.sites.terminal"), glyph: G.terminal, onSelect: () => act.mutate(() => openSiteTerminal(s.name)) },
    { label: t("web.sites.extra.title"), glyph: G.edit, onSelect: () => act.mutate(() => openNginxFile(`extra:${s.name}`)) },
    {
      label: s.kind === "auto" ? t("web.sites.hide.title") : t("web.sites.remove.title"),
      glyph: G.hide,
      onSelect: () =>
        onChange(
          s.kind === "auto" ? { kind: "hide", name: s.name } : { kind: "remove", name: s.name },
          t("web.sites.change.title", {
            site: domain,
            what: s.kind === "auto" ? t("web.sites.what.hide") : t("web.sites.what.remove"),
          }),
        ),
    },
    ...(s.kind === "auto"
      ? [{ label: t("web.sites.delete.title"), glyph: G.delete, danger: true, onSelect: onDelete }]
      : []),
  ];
  return (
    <div className="flex flex-col gap-1" onContextMenu={menu.onContextMenu}>
    <Expander
      open={open}
      onOpenChange={setOpen}
      icon={
        icon && icon !== badIcon ? (
          <img src={icon} alt="" draggable={false} className="size-5 object-contain" onError={() => setBadIcon(icon)} />
        ) : (
          <FluentIcon glyph={G.globe} size={20} />
        )
      }
      title={
        <span className="flex items-center gap-2">
          {domain}
          {s.https && certOk && <FluentIcon glyph={G.lock} size={12} className="text-fg-2" />}
          {(hasProblem || mismatch) && <StatusIcon status="warning" size={12} />}
          {s.kind === "manual" && <span className="text-caption text-fg-3">{t("web.sites.manual")}</span>}
          {shared && (
            <span className="flex items-center gap-1 text-caption text-accent-fg">
              <FluentIcon glyph={G.share} size={12} />
              {t("web.sites.shared")}
            </span>
          )}
        </span>
      }
      description={
        <>
          {phpText(s)} · <span className="selectable text-mono">{s.root}</span>
          {check && (
            <span className={cn("ms-1", check.ok && check.status ? "text-fg-3" : "text-caution")}>
              {" "}
              ·{" "}
              {check.status
                ? check.php
                  ? t("web.sites.check.answeredPhp", { status: check.status, php: check.php })
                  : t("web.sites.check.answered", { status: check.status })
                : t("web.sites.check.noAnswer")}
            </span>
          )}
        </>
      }
      actions={
        <>
          <Button
            disabled={!running}
            title={running ? domain : startNginx}
            onClick={() => act.mutate(() => openSite(s.name))}
          >
            <FluentIcon glyph={G.globe} />
            {t("web.sites.open")}
          </Button>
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
        {hasProblem && (
          <div className="px-4 pt-3">
            <InfoBar status="warning" title={t("web.sites.problems")}>
              {s.problems.map(problemText).join("; ")}.
            </InfoBar>
          </div>
        )}
        {check?.error && (
          <div className="px-4 pt-3">
            <InfoBar status="warning" title={t("web.sites.check.problem")} detail={check.error} />
          </div>
        )}
        {shareOn && (
          <ShareRow site={domain} shared={shared} running={running} onShare={onShare} onStop={onStopShare} />
        )}
        <ExpanderRow
          title={t("web.sites.php.title")}
          description={
            s.composerPhp
              ? `${t("web.sites.php.composer", { php: s.composerPhp })} ${t("web.sites.php.groups")}`
              : t("web.sites.php.groups")
          }
        >
          <select
            className="textbox w-56"
            aria-label={t("web.sites.php.title")}
            value={s.phpChoice}
            onChange={(e) =>
              set(
                { php: e.target.value },
                e.target.value === "active" ? t("web.sites.what.phpActive") : `PHP ${e.target.value}`,
              )
            }
          >
            <option value="active">
              {t("web.sites.php.activeOption", { php: w.activePhp ?? t("web.sites.php.none") })}
            </option>
            {w.phpLines.map((l) => (
              <option key={l.line} value={l.line}>
                PHP {l.line} ({l.version})
              </option>
            ))}
            {s.phpChoice !== "active" && !w.phpLines.some((l) => l.line === s.phpChoice) && (
              <option value={s.phpChoice}>{t("web.sites.php.notInstalled", { php: s.phpChoice })}</option>
            )}
          </select>
        </ExpanderRow>
        <ExpanderRow
          title="HTTPS"
          description={
            !s.https
              ? t("web.sites.https.off")
              : cert && "not_after" in cert && certOk
                ? t("web.sites.https.cert", { date: formatDate(`${cert.not_after}T12:00:00`) })
                : t("web.sites.https.waiting")
          }
        >
          <Switch
            aria-label="HTTPS"
            checked={s.https}
            onCheckedChange={(v) => set({ https: v }, v ? t("web.sites.what.httpsOn") : t("web.sites.what.httpsOff"))}
          />
        </ExpanderRow>
        <TextSetting
          title={t("web.sites.domains.title")}
          description={t("web.sites.domains.description")}
          value={s.domains.join(", ")}
          onSave={(v) =>
            set({ domains: v.split(",").map((x) => x.trim()).filter(Boolean) }, t("web.sites.what.domains"))
          }
        />
        <TextSetting
          title={t("web.sites.upload.title")}
          description={t("web.sites.upload.description")}
          value={s.clientMaxBodySize ?? ""}
          placeholder="2000M"
          width="w-28"
          onSave={(v) => set({ maxBody: v }, t("web.sites.what.upload"))}
        />
        <TextSetting
          title={t("web.sites.listen.title")}
          description={t("web.sites.listen.description")}
          value={s.listen[0]?.address ?? ""}
          placeholder="127.0.0.1:8000"
          width="w-44"
          onSave={(v) => set({ listen: v }, t("web.sites.what.listen"))}
        />
        <ExpanderRow title={t("web.sites.extra.title")} description={t("web.sites.extra.description")}>
          <Button onClick={() => act.mutate(() => openNginxFile(`extra:${s.name}`))}>
            <FluentIcon glyph={G.edit} />
            {t("web.sites.extra.open")}
          </Button>
          <Button
            onClick={() =>
              onChange(
                { kind: "set", name: s.name, edit: {} },
                t("web.sites.change.title", { site: domain, what: t("web.sites.what.rules") }),
              )
            }
          >
            {t("web.sites.extra.apply")}
          </Button>
        </ExpanderRow>
      </div>
    </Expander>
    </div>
  );
}

function AddSite({ onChange }: { onChange: (c: SiteChange, title: string) => void }) {
  const t = useT();
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const ok = /^[a-z0-9_-]+$/.test(name) && /^[a-zA-Z]:\\/.test(folder);
  return (
    <SettingsCard
      icon={<FluentIcon glyph={G.add} size={20} />}
      title={t("web.sites.add.title")}
      description={t("web.sites.add.description", { name: name || t("web.sites.add.namePlaceholderTag") })}
    >
      <input
        className="textbox w-28"
        placeholder={t("web.sites.add.name")}
        aria-label={t("web.sites.add.name")}
        value={name}
        spellCheck={false}
        onChange={(e) => setName(e.target.value.toLowerCase())}
      />
      <input
        className="textbox w-48"
        placeholder={t("web.sites.add.folder")}
        aria-label={t("web.sites.add.folderLabel")}
        value={folder}
        spellCheck={false}
        onChange={(e) => setFolder(e.target.value)}
      />
      <Button
        disabled={!ok}
        onClick={() => onChange({ kind: "add", name, folder, edit: {} }, t("web.sites.add.changeTitle", { name }))}
      >
        {t("web.sites.add.button")}
      </Button>
    </SettingsCard>
  );
}

export function SitesPage({
  onOpenDomains,
  onNewProject,
}: {
  onOpenDomains: () => void;
  onNewProject: () => void;
}) {
  const navigation = useNavigation();
  const features = useFeatures();
  const t = useT();
  const web = useWeb();
  const svc = useServices();
  const dns = useDns();
  const [change, setChange] = useState<{ c: SiteChange; title: string } | null>(null);
  const [root, setRoot] = useState("");
  const [q, setQ] = useState("");
  const [deleting, setDeleting] = useState<{ folder: string; name: string } | null>(null);
  const check = useMutation({ mutationFn: checkSites });
  const shares = useShares();
  const share = useShareAction();
  const sharedOf = new Map((shares.data ?? []).map((x) => [x.site, x]));
  const running = svc.data?.services.some((s) => s.key === "nginx" && s.state === "running") ?? false;
  const onChange = (c: SiteChange, title: string) => setChange({ c, title });
  // The favicons, read again when a site or its folder changes.
  const iconKey = web.data?.sites.map((s) => `${s.name}=${s.root}`).join("|");
  const icons = useQuery({
    queryKey: ["site-icons", iconKey],
    queryFn: getSiteIcons,
    enabled: iconKey !== undefined,
    staleTime: 60_000,
  });

  if (web.isPending) return <ToolPending />;
  if (web.isError) return <ToolPending error={web.error} />;
  const w = web.data;
  const checks = new Map((check.data ?? []).map((c) => [c.name, c]));
  const bad = (check.data ?? []).filter((c) => !c.ok || !c.status).length;
  const term = q.trim().toLowerCase();
  const shown = w.sites.filter(
    (s) => !term || s.name.toLowerCase().includes(term) || s.domains.some((d) => d.toLowerCase().includes(term)),
  );
  return (
    <>
      <PageHeader
        subtitle={[
          t("web.nginx.sites", { count: w.sites.length }),
          w.nginxActive ? `Nginx ${w.nginxActive}` : null,
          t("web.sites.loopback"),
          running ? null : t("web.sites.nginxStopped"),
        ]
          .filter(Boolean)
          .join(" · ")}
        commands={
          <CommandBar
            primary={[
              { label: t("common.pages.newProject.title"), glyph: G.add, accent: true, onClick: onNewProject },
              {
                label: check.isPending ? t("web.sites.check.running") : t("web.sites.check.button"),
                glyph: G.check,
                disabled: !running || check.isPending,
                title: running ? undefined : t("web.share.startNginx"),
                onClick: () => check.mutate(),
              },
            ]}
            more={
              w.laragon
                ? [
                    {
                      label: t("web.sites.laragon.button"),
                      glyph: G.download,
                      onSelect: () => onChange({ kind: "import-laragon" }, t("web.sites.laragon.title")),
                    },
                  ]
                : []
            }
          />
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {!w.nginxInstalled && (
          <InfoBar status="info" title={t("web.sites.noNginxTitle")}>
            {t("web.sites.noNginx")}{" "}
            <Button onClick={() => navigation.open("nginx")}>{t("web.sites.installNginx")}</Button>
          </InfoBar>
        )}
        {w.hosts.missing.length > 0 && dns.data && !dnsServes(dns.data) && (
          <InfoBar status="warning" title={t("web.sites.hostsMissing", { count: w.hosts.missing.length })}>
            {t("web.sites.hostsMissingText")} <Button onClick={onOpenDomains}>{t("web.sites.seeDomains")}</Button>
          </InfoBar>
        )}
        {w.ssl.trusted === false && (
          <InfoBar status="warning" title={t("web.sites.untrusted")}>
            <Button onClick={onOpenDomains}>{t("web.sites.trustInDomains")}</Button>
          </InfoBar>
        )}
        {check.isError && (
          <InfoBar status="error" title={t("web.sites.check.failed")} detail={String(check.error)} />
        )}
        {share.error && (
          <InfoBar status="error" title={t("web.sites.shareFailed")} detail={String(share.error)} />
        )}
        {share.installing && (
          <InfoBar status="info" title={t("web.sites.downloading")}>
            {t("web.sites.downloadingText")}
          </InfoBar>
        )}
        {share.share.isSuccess && share.share.data.service.found && (
          <InfoBar status="ok" title={t("web.sites.sharedNow", { site: share.share.data.site })}>
            <span className="selectable text-mono">{share.share.data.service.found}</span>
          </InfoBar>
        )}
        <SharedNow
          shares={shares.data ?? []}
          onStop={(site) => share.stop.mutate(site)}
          stopping={share.stop.isPending ? share.stop.variables : undefined}
        />
        {check.isSuccess && (
          <InfoBar
            status={bad ? "warning" : "ok"}
            title={bad ? t("web.sites.check.bad", { count: bad }) : t("web.sites.check.allOk")}
          >
            {t("web.sites.check.how")}
          </InfoBar>
        )}

        <DeleteJobs />
        <DeleteProjectDialog target={deleting} onClose={() => setDeleting(null)} />
        <SettingsGroup title={t("common.pages.sites.title")}>
          {w.sites.length > 0 && (
            <SettingsCard
              icon={<FluentIcon glyph={G.search} size={20} />}
              title={t("web.sites.search.title")}
              description={t("web.sites.search.description")}
            >
              <input
                type="search"
                className="textbox w-64"
                placeholder={t("web.sites.search.placeholder")}
                aria-label={t("web.sites.search.title")}
                value={q}
                spellCheck={false}
                onChange={(e) => setQ(e.target.value)}
              />
            </SettingsCard>
          )}
          {w.sites.length === 0 && (
            <EmptyState
              glyph={G.globe}
              title={t("web.sites.empty.title")}
              description={t("web.sites.empty.description", { roots: w.roots.join(t("web.sites.empty.or")) })}
            />
          )}
          {w.sites.length > 0 && shown.length === 0 && (
            <EmptyState glyph={G.search} title={t("web.sites.search.none", { query: q.trim() })} />
          )}
          {shown.map((s) => (
            <SiteCard
              key={s.name}
              s={s}
              w={w}
              icon={icons.data?.[s.name]}
              running={running}
              check={checks.get(s.name)}
              onChange={onChange}
              shared={sharedOf.get(s.name)}
              sharing={share.busySite === s.name}
              onShare={(mail) => share.start(s.name, mail)}
              onStopShare={() => share.stop.mutate(s.name)}
              onDelete={() => setDeleting({ folder: s.folder, name: s.name })}
            />
          ))}
          <AddSite onChange={onChange} />
        </SettingsGroup>

        <SettingsGroup title={t("web.sites.roots.title")}>
          {w.roots.map((r) => (
            <SettingsCard
              key={r}
              icon={<FluentIcon glyph={G.folder} size={20} />}
              title={<span className="selectable text-mono">{r}</span>}
              description={t("web.sites.roots.each")}
            >
              <Button onClick={() => onChange({ kind: "remove-root", dir: r }, t("web.sites.roots.removeTitle", { dir: r }))}>
                {t("web.sites.hide.button")}
              </Button>
            </SettingsCard>
          ))}
          <SettingsCard
            icon={<FluentIcon glyph={G.add} size={20} />}
            title={t("web.sites.roots.other")}
            description={t("web.sites.roots.otherDescription")}
          >
            <input
              className="textbox w-48"
              placeholder={t("web.sites.roots.placeholder")}
              aria-label={t("web.sites.roots.other")}
              value={root}
              spellCheck={false}
              onChange={(e) => setRoot(e.target.value)}
            />
            <Button
              disabled={!/^[a-zA-Z]:\\/.test(root)}
              onClick={() => onChange({ kind: "add-root", dir: root }, t("web.sites.roots.addTitle", { dir: root }))}
            >
              {t("web.sites.add.button")}
            </Button>
          </SettingsCard>
        </SettingsGroup>

        {features.on("share") && <TunnelExpander />}
      </div>
      <ChangeDialog change={change?.c ?? null} title={change?.title ?? ""} onClose={() => setChange(null)} />
      {share.dialog}
    </>
  );
}
