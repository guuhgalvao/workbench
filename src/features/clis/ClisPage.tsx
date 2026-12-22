// The screen "CLIs" (phase 25), under Projetos in the navigation pane: the
// CLIs Workbench installs (one version each, in bin\<id>, with a PATH entry
// of their own) and the ones it only detects (the version, where they are,
// who installed them and the official link). The account shows only the
// identity; the commands that ask a server run only when asked.
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useT, type T } from "../../lib/i18n";
import { formatDateTime } from "../../lib/format";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, ExpanderRow, InfoBar, PageHeader, SettingsGroup } from "../../components/Settings";
import { CommandBar } from "../../components/settings/CommandBar";
import { EmptyState } from "../../components/settings/EmptyState";
import { LoadingState } from "../../components/settings/LoadingState";
import { MoreMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { AdminDialog } from "../doctor/AdminDialog";
import type { AdminRequest } from "../doctor/api";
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
import {
  applyCliRemove,
  applyCliUnpath,
  getCliAccount,
  getCliCatalog,
  getCliLatest,
  getClis,
  getDocker,
  installCli,
  openAppsSettings,
  openCliFolder,
  openCliLink,
  planCliRemove,
  planCliUnpath,
  updateCli,
  type CliFound,
  type CliView,
} from "./api";

const Mono = ({ children }: { children: string }) => <span className="selectable text-mono break-all">{children}</span>;

function originText(t: T, f: CliFound) {
  return t(`clis.origin.${f.origin}`);
}

/** "2.31.0 · Program Files", or "Not found"; with the newest version
 *  already looked for, when it is newer. */
function summary(t: T, c: CliView, newest?: string | null) {
  const first = c.found.find((f) => f.first) ?? c.found[0];
  if (!first) return t("clis.notFound");
  const version = first.version ?? t("clis.unknownVersion");
  const text = t("clis.foundAs", { version, origin: originText(t, first) });
  return newest && first.version && newerThan(newest, first.version)
    ? `${text} · ${t("clis.latest.available", { version: newest })}`
    : text;
}

/** The newest version of a CLI only detected: the cache when the row shows;
 *  the official source of the vendor only by the button. */
function useLatest(c: CliView) {
  const qc = useQueryClient();
  const key = ["cli-latest", c.id];
  const cached = useQuery({
    queryKey: key,
    queryFn: () => getCliLatest(c.id, false),
    enabled: c.latest,
    staleTime: Infinity,
  });
  const check = useMutation({
    mutationFn: () => getCliLatest(c.id, true),
    onSuccess: (data) => qc.setQueryData(key, data),
  });
  return { view: cached.data, check };
}

function Latest({ c, latest }: { c: CliView; latest: ReturnType<typeof useLatest> }) {
  const t = useT();
  const v = latest.view;
  const { check } = latest;
  const text = check.isPending
    ? t("clis.latest.checking")
    : check.isError
      ? t("clis.latest.failed")
      : v?.version
        ? t("clis.latest.newest", { version: v.version, when: v.fetchedAt ? formatDateTime(v.fetchedAt) : "" })
        : t("clis.latest.never");
  return (
    <ExpanderRow
      title={t("clis.latest.title")}
      description={v?.refreshError && !check.isPending ? `${text} · ${t("clis.latest.stale")}` : text}
    >
      <Button disabled={check.isPending || c.found.length === 0} onClick={() => check.mutate()}>
        {t("clis.latest.check")}
      </Button>
    </ExpanderRow>
  );
}

/** The account: a local one is read when the row shows; one that asks a
 *  server, only by the button. */
function Account({ c }: { c: CliView }) {
  const t = useT();
  const [asked, setAsked] = useState(false);
  const network = c.accountNetwork;
  const q = useQuery({
    queryKey: ["cli-account", c.id, asked],
    queryFn: () => getCliAccount(c.id, asked),
    enabled: c.found.length > 0 && (!network || asked),
    staleTime: 60_000,
  });
  const v = q.data;
  const text = q.isFetching
    ? t("clis.account.reading")
    : q.isError
      ? t("clis.account.failed")
      : !v || v.state === "not-asked"
        ? t("clis.account.notAsked")
        : v.state === "signed-in"
          ? (v.identity ?? "")
          : t(`clis.account.${v.state === "signed-out" ? "signedOut" : v.state === "none" ? "none" : "failed"}`);
  return (
    <ExpanderRow title={t("clis.account.title")} description={text}>
      {network && (
        <Button disabled={q.isFetching} onClick={() => (asked ? q.refetch() : setAsked(true))}>
          {t("clis.account.check")}
        </Button>
      )}
    </ExpanderRow>
  );
}

function Copies({ c }: { c: CliView }) {
  const t = useT();
  const [unpath, setUnpath] = useState<CliFound | null>(null);
  if (c.found.length === 0) return <ExpanderRow description={t("clis.notFoundText")} />;
  // Another copy of a managed CLI installed by Workbench can leave the PATH
  // (its folder's entry); any copy not of Workbench, nor an npm global, is
  // uninstalled in Windows (Workbench never uninstalls it).
  const more = (f: CliFound): MenuItem[] => [
    ...(c.managed && c.installed && f.onPath && (f.origin === "system" || f.origin === "user")
      ? [{ label: t("clis.unpath.action"), glyph: G.dismiss, onSelect: () => setUnpath(f) }]
      : []),
    ...(f.origin !== "workbench" && f.origin !== "npm"
      ? [{ label: t("clis.unpath.uninstall"), glyph: G.apps, onSelect: () => void openAppsSettings() }]
      : []),
  ];
  return (
    <>
      {c.found.map((f) => (
        <ExpanderRow
          key={f.path}
          title={`${f.version ?? t("clis.unknownVersion")} · ${originText(t, f)}${
            f.first ? ` · ${t("clis.first")}` : f.onPath ? "" : ` · ${t("clis.outOfPath")}`
          }`}
          description={<Mono>{f.path}</Mono>}
        >
          <div className="flex items-center gap-1">
            <Button onClick={() => void openCliFolder(c.id, f.path)}>
              <FluentIcon glyph={G.folder} />
              {t("clis.openFolder")}
            </Button>
            {/* The same column on every row, with or without the menu. */}
            {more(f).length > 0 ? <MoreMenu items={more(f)} /> : <span aria-hidden className="size-8 shrink-0" />}
          </div>
        </ExpanderRow>
      ))}
      <UnpathDialog c={c} copy={unpath} onClose={() => setUnpath(null)} />
    </>
  );
}

/** Another copy out of the PATH: the user PATH here, the system PATH by the
 *  elevated `cli-system` action. A refused plan says why. */
function UnpathDialog({ c, copy, onClose }: { c: CliView; copy: CliFound | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const [admin, setAdmin] = useState<AdminRequest | null>(null);
  const plan = useQuery({
    queryKey: ["cli-unpath", c.id, copy?.path],
    queryFn: () => planCliUnpath(c.id, copy!.path),
    enabled: !!copy,
    staleTime: 0,
  });
  const p = plan.data;
  const done = () => {
    void qc.invalidateQueries({ queryKey: ["clis"] });
    void qc.invalidateQueries({ queryKey: ["cli-unpath"] });
    void qc.invalidateQueries({ queryKey: ["conflicts"] });
  };
  const apply = useMutation({
    mutationFn: () => applyCliUnpath(c.id, copy!.path, p!.user.current.raw),
    onSuccess: () => {
      done();
      if (p!.system.length === 0) onClose();
    },
  });
  const refusal = p?.refusal
    ? t(`clis.unpath.refused.${p.refusal}`, { name: c.label, others: p.others.join(", ") })
    : null;
  return (
    <>
      <Dialog open={!!copy && !admin} onOpenChange={(o) => !o && !apply.isPending && onClose()}>
        <DialogContent>
          <DialogBody>
            <DialogTitle>{t("clis.unpath.title", { name: c.label })}</DialogTitle>
            <DialogDescription className="text-fg-2">{t("clis.unpath.text", { name: c.label })}</DialogDescription>
            {copy && (
              <p className="mt-3 text-body">
                <Mono>{copy.path}</Mono>
              </p>
            )}
            {plan.isPending && copy && <p className="mt-3 text-body text-fg-2">{t("clis.unpath.reading")}</p>}
            {refusal && (
              <div className="mt-3">
                <InfoBar status="warning" title={t("clis.unpath.refused.title")} detail={refusal} />
              </div>
            )}
            {p && !p.refusal && (
              <ul className="mt-3 flex flex-col gap-2 text-body">
                {p.user.removed.map((e) => (
                  <li key={`u${e}`}>
                    <div className="text-caption text-fg-2">{t("clis.unpath.user")}</div>
                    <Mono>{e}</Mono>
                  </li>
                ))}
                {p.system.map((e) => (
                  <li key={`s${e}`}>
                    <div className="text-caption text-fg-2">{t("clis.unpath.system")}</div>
                    <Mono>{e}</Mono>
                  </li>
                ))}
              </ul>
            )}
            {(plan.error ?? apply.error) && (
              <div className="mt-3">
                <InfoBar status="error" title={t("clis.unpath.failed")} detail={String(plan.error ?? apply.error)} />
              </div>
            )}
          </DialogBody>
          <DialogFooter>
            {p && !p.refusal && p.user.removed.length > 0 && (
              <Button variant="accent" disabled={apply.isPending} onClick={() => apply.mutate()}>
                {t("clis.unpath.userConfirm")}
              </Button>
            )}
            {p && !p.refusal && p.system.length > 0 && (
              <Button
                variant={p.user.removed.length > 0 ? "standard" : "accent"}
                onClick={() => setAdmin({ action: "cli-system", options: { cli: c.id, entries: p.system } })}
              >
                {t("clis.unpath.systemConfirm")}
              </Button>
            )}
            <DialogClose asChild>
              <Button>{t("common.actions.cancel")}</Button>
            </DialogClose>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <AdminDialog
        request={admin}
        onClose={() => {
          setAdmin(null);
          done();
          onClose();
        }}
      />
    </>
  );
}

/** Docker (phase 25): the engine, the context and Compose. Local only: the
 *  engine is asked only through a pipe of this PC. */
function DockerRows() {
  const t = useT();
  const q = useQuery({ queryKey: ["docker"], queryFn: getDocker, staleTime: 30_000 });
  const s = q.data;
  if (q.isPending) return <ExpanderRow title={t("clis.docker.engine")} description={t("clis.account.reading")} />;
  if (!s) return null;
  const e = s.engine;
  const engine =
    e.state === "running"
      ? e.version
        ? t("clis.docker.running", { version: e.version })
        : t("clis.docker.starting")
      : e.state === "stopped"
        ? t("clis.docker.stopped")
        : e.state === "notAsked" && s.endpoint.kind === "remote"
          ? t("clis.docker.remote", { scheme: s.endpoint.scheme })
          : t("clis.docker.unknown");
  return (
    <>
      <ExpanderRow title={t("clis.docker.engine")} description={engine} />
      <ExpanderRow title={t("clis.docker.context")} description={s.context ?? t("clis.docker.unknown")} />
      <ExpanderRow title={t("clis.docker.compose")} description={s.compose ?? t("clis.docker.noCompose")} />
      <ExpanderRow description={t("clis.docker.note")} />
    </>
  );
}

function DetectedRow({ c }: { c: CliView }) {
  const t = useT();
  const latest = useLatest(c);
  return (
    <Expander
      icon={<FluentIcon glyph={G.terminal} size={20} />}
      title={c.label}
      description={summary(t, c, latest.view?.version)}
      actions={
        <Button onClick={() => void openCliLink(c.id)}>
          <FluentIcon glyph={G.globe} />
          {t("clis.link")}
        </Button>
      }
    >
      <Copies c={c} />
      {c.id === "docker" && c.found.length > 0 && <DockerRows />}
      {c.latest && c.found.length > 0 && <Latest c={c} latest={latest} />}
      {c.account && c.found.length > 0 && <Account c={c} />}
    </Expander>
  );
}

function ManagedRow({ c, onRemove, onShowDoctor }: { c: CliView; onRemove: () => void; onShowDoctor: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const catalog = useQuery({
    queryKey: ["cli-catalog", c.id],
    queryFn: () => getCliCatalog(c.id, false),
    staleTime: 60_000,
  });
  const refresh = useMutation({
    mutationFn: () => getCliCatalog(c.id, true),
    onSuccess: (data) => qc.setQueryData(["cli-catalog", c.id], data),
  });
  const install = useMutation({ mutationFn: () => installCli(c.id, null) });
  const update = useMutation({ mutationFn: () => updateCli(c.id) });
  const newest = catalog.data?.releases[0]?.version;
  const ours = c.installed;
  const canUpdate = !!ours && !!newest && newerThan(newest, ours.version);
  const description = ours
    ? canUpdate
      ? t("clis.managed.update", { version: ours.version, newest: newest ?? "" })
      : t("clis.managed.installed", { version: ours.version })
    : newest
      ? t("clis.managed.notInstalled", { newest })
      : t("clis.managed.noList");
  const main = !ours ? (
    newest ? (
      <Button variant="accent" disabled={install.isPending} onClick={() => install.mutate()}>
        {t("clis.managed.install")}
      </Button>
    ) : (
      <Button disabled={refresh.isPending} onClick={() => refresh.mutate()}>
        {t("clis.managed.check")}
      </Button>
    )
  ) : canUpdate ? (
    <Button variant="accent" disabled={update.isPending} onClick={() => update.mutate()}>
      {t("clis.managed.updateTo", { version: newest ?? "" })}
    </Button>
  ) : null;
  const more: MenuItem[] = [
    ...(ours ? [{ label: t("clis.managed.check"), glyph: G.refresh, onSelect: () => refresh.mutate() }] : []),
    { label: t("clis.link"), glyph: G.globe, onSelect: () => void openCliLink(c.id) },
    ...(ours ? [{ label: t("clis.managed.remove"), glyph: G.delete, danger: true, onSelect: onRemove }] : []),
  ];
  const failed = install.error ?? update.error ?? refresh.error;
  return (
    <Expander
      icon={<FluentIcon glyph={G.terminal} size={20} />}
      title={c.label}
      description={description}
      actions={
        <>
          {main}
          <MoreMenu items={more} />
        </>
      }
    >
      {failed && <ExpanderRow description={String(failed)} />}
      {ours && c.pathEntry && (
        <ExpanderRow
          title={t("clis.managed.path")}
          description={
            <>
              <Mono>{c.pathEntry}</Mono>
              {!c.pathOk && <div>{t("clis.managed.pathMissing")}</div>}
            </>
          }
        >
          {!c.pathOk && <Button onClick={onShowDoctor}>{t("clis.openDoctor")}</Button>}
        </ExpanderRow>
      )}
      <Copies c={c} />
      {c.account && c.found.length > 0 && <Account c={c} />}
    </Expander>
  );
}

function RemoveDialog({ id, onClose }: { id: string | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const [deletePackage, setDeletePackage] = useState(true);
  const plan = useQuery({ queryKey: ["cli-remove", id], queryFn: () => planCliRemove(id ?? ""), enabled: !!id });
  const apply = useMutation({
    mutationFn: () => applyCliRemove(id ?? "", deletePackage),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["clis"] });
      onClose();
    },
  });
  const p = plan.data;
  return (
    <Dialog open={!!id} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogBody>
          <DialogTitle>{t("clis.remove.title", { name: p?.installed.name ?? id ?? "" })}</DialogTitle>
          <DialogDescription className="text-fg-2">{t("clis.remove.text")}</DialogDescription>
          {p && (
            <ul className="mt-3 flex flex-col gap-1 text-body">
              <li>
                <Mono>{p.installed.dir}</Mono>
              </li>
              <li>
                <Mono>{p.link}</Mono>
              </li>
            </ul>
          )}
          {p && p.packages.length > 0 && (
            <label className="mt-3 flex items-center gap-2 text-body">
              <input type="checkbox" checked={deletePackage} onChange={(e) => setDeletePackage(e.target.checked)} />
              {t("clis.remove.package")}
            </label>
          )}
          {(plan.error ?? apply.error) && (
            <InfoBar status="error" title={t("clis.remove.failed")} detail={String(plan.error ?? apply.error)} />
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="accent" disabled={!p || apply.isPending} onClick={() => apply.mutate()}>
            {t("clis.remove.confirm")}
          </Button>
          <DialogClose asChild>
            <Button>{t("common.actions.cancel")}</Button>
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** `a` is a newer version than `b` (numbers compared part by part). */
function newerThan(a: string, b: string): boolean {
  const pa = a.split(".").map(Number);
  const pb = b.split(".").map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d !== 0) return d > 0;
  }
  return false;
}

export function ClisPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const list = useQuery({ queryKey: ["clis"], queryFn: getClis, staleTime: 30_000 });
  const ids = new Set((list.data ?? []).filter((c) => c.managed).map((c) => c.id));
  const jobs = useJobs().filter((j) => ids.has(j.tool));
  const qc = useQueryClient();
  // An install or update that ends changes the list and the catalog.
  const finished = jobs
    .filter((j) => j.status === "done")
    .map((j) => j.id)
    .join(",");
  useEffect(() => {
    if (!finished) return;
    void qc.invalidateQueries({ queryKey: ["clis"] });
    void qc.invalidateQueries({ queryKey: ["cli-catalog"] });
  }, [finished, qc]);
  const [removing, setRemoving] = useState<string | null>(null);
  const managed = (list.data ?? []).filter((c) => c.managed);
  const detected = (list.data ?? []).filter((c) => !c.managed);
  return (
    <>
      <PageHeader
        subtitle={t("clis.subtitle")}
        commands={
          <CommandBar
            primary={[
              {
                label: t("clis.reload"),
                glyph: G.refresh,
                disabled: list.isFetching,
                onClick: () => {
                  void list.refetch();
                  // Only the cache: a check run in a terminal shows here.
                  void qc.invalidateQueries({ queryKey: ["cli-latest"] });
                  void qc.invalidateQueries({ queryKey: ["docker"] });
                },
              },
            ]}
          />
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {list.isPending && <LoadingState />}
        {list.isError && <InfoBar status="error" title={t("common.states.readFailed")} detail={String(list.error)} />}
        {managed.length > 0 && (
          <SettingsGroup title={t("clis.managed.title")}>
            {managed.map((c) => (
              <ManagedRow key={c.id} c={c} onRemove={() => setRemoving(c.id)} onShowDoctor={onShowDoctor} />
            ))}
          </SettingsGroup>
        )}
        <JobsGroup jobs={jobs} />
        {list.data && (
          <SettingsGroup title={t("clis.detected.title")}>
            {detected.length === 0 ? (
              <EmptyState glyph={G.terminal} title={t("clis.detected.empty")} />
            ) : (
              detected.map((c) => <DetectedRow key={c.id} c={c} />)
            )}
          </SettingsGroup>
        )}
        {list.data && <InfoBar status="info" title={t("clis.privacy.title")} detail={t("clis.privacy.text")} />}
      </div>
      <RemoveDialog id={removing} onClose={() => setRemoving(null)} />
    </>
  );
}
