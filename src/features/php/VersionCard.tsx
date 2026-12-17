import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";

import type { Build, UpdateHint } from "../../lib/api";
import {
  type BuildReport,
  editIni,
  type ExtensionStatus,
  getBuildDetails,
  openFolder,
  openTerminal,
} from "./api";
import { deviationText } from "./text";
import { getT, useT } from "../../lib/i18n";
import { cn } from "../../lib/utils";
import { FluentIcon, G } from "../../components/FluentIcon";
import { Expander, ExpanderRow, InfoBar } from "../../components/Settings";
import { MoreMenu, useRowMenu, type MenuItem } from "../../components/settings/MoreMenu";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";

/** Collapsed card of a PHP build; expands into folder, php.ini, terminal,
 * extensions vs the profile and the other differences. */
export function VersionCard({
  build,
  issues,
  switching,
  onUse,
  update,
  onUpdate,
  onRemove,
  only,
  onDeletePackage,
}: {
  build: Build;
  /** Profile warnings for this build, from the doctor (undefined while loading). */
  issues?: number;
  switching: boolean;
  onUse: () => void;
  /** A newer patch of the same minor (from the cached catalog). */
  update?: UpdateHint;
  onUpdate: () => void;
  onRemove: () => void;
  /** The only build: it may be removed even when active. */
  only: boolean;
  /** Set when its downloaded package is still there. */
  onDeletePackage?: () => void;
}) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const menu = useRowMenu();
  const action = useMutation({ mutationFn: (f: () => Promise<unknown>) => f() });
  // One main action on the row (update, or use); the rest is in the "…".
  const items: MenuItem[] = [
    { label: t("php.card.editIni"), glyph: G.edit, onSelect: () => action.mutate(() => editIni(build.name)) },
    { label: t("versions.tool.openFolder"), glyph: G.folder, onSelect: () => action.mutate(() => openFolder(build.name)) },
    { label: t("versions.tool.openTerminal"), glyph: G.terminal, onSelect: () => action.mutate(() => openTerminal(build.name)) },
    {
      label: t("versions.tool.copyPath"),
      glyph: G.copy,
      onSelect: () => action.mutate(() => navigator.clipboard.writeText(build.dir)),
    },
    ...(onDeletePackage
      ? [{ label: t("versions.available.deletePackage"), glyph: G.delete, danger: true, onSelect: onDeletePackage }]
      : []),
    { label: t("versions.tool.moveToTrash"), glyph: G.delete, danger: true, disabled: build.active && !only, onSelect: onRemove },
  ];
  const description = (
    <>
      {build.compiler} · NTS · x64
      {!!issues && (
        <span className="text-caution">
          {" · "}
          {t("php.card.differences", { count: issues })}
        </span>
      )}
    </>
  );
  return (
    <div className="flex flex-col gap-1" onContextMenu={menu.onContextMenu}>
    <Expander
      open={open}
      onOpenChange={setOpen}
      icon={<FluentIcon glyph={G.code} size={20} />}
      title={`PHP ${build.version}`}
      description={description}
      actions={
        <>
        {update && (
          <Button onClick={onUpdate} title={t("versions.tool.installsBeside", { version: update.version })}>
            <FluentIcon glyph={G.sync} />
            {t("versions.tool.updateTo", { version: update.version })}
          </Button>
        )}
        {build.active ? (
          <span className="flex items-center gap-2 text-body text-fg-2">
            <StatusIcon status="ok" />
            {t("versions.tool.active")}
          </span>
        ) : (
          <Button variant="accent" disabled={switching} onClick={onUse}>
            {t("versions.tool.use")}
          </Button>
        )}
        <MoreMenu items={items} menu={menu} />
        </>
      }
    >
      {open && <VersionDetails name={build.name} />}
    </Expander>
    {action.isError && <InfoBar status="error" title={t("common.service.failedAction")} detail={String(action.error)} />}
    </div>
  );
}

function VersionDetails({ name }: { name: string }) {
  const t = useT();
  const details = useQuery({
    queryKey: ["build-details", name],
    queryFn: () => getBuildDetails(name),
  });

  const d = details.data;
  const report = d?.report ?? null;

  return (
    <div>
      <ExpanderRow
        title={t("versions.tool.folder")}
        description={<span className="selectable text-mono break-all">{d?.dir ?? "…"}</span>}
      />

      <ExpanderRow
        title={
          <span className="flex items-center gap-2">
            php.ini <IniState report={report} loading={details.isPending} />
          </span>
        }
        description={<span className="selectable text-mono break-all">{d?.ini ?? "…"}</span>}
      />

      {details.isPending && (
        <ExpanderRow description={t("php.card.comparing")} />
      )}
      {details.isError && (
        <ExpanderRow description={<span className="text-critical">{String(details.error)}</span>} />
      )}
      {d?.report_error && (
        <ExpanderRow
          title={t("php.card.extensions")}
          description={<span className="text-critical">{d.report_error}</span>}
        />
      )}
      {report && <ProfileRows report={report} />}
    </div>
  );
}

function IniState({ report, loading }: { report: BuildReport | null; loading: boolean }) {
  const t = useT();
  if (loading || !report) return null;
  if (!report.ini_exists)
    return (
      <span className="flex items-center gap-1 text-caption text-critical">
        <StatusIcon status="error" size={12} /> {t("php.card.iniMissing")}
      </span>
    );
  const missing = report.extensions.filter(
    (e) => e.state === "missing" || e.state === "built-in-with-line",
  ).length;
  const n = missing + report.deviations.length;
  return n === 0 ? (
    <span className="flex items-center gap-1 text-caption text-fg-2">
      <StatusIcon status="ok" size={12} /> {t("php.card.sameAsProfile")}
    </span>
  ) : (
    <span className="flex items-center gap-1 text-caption text-fg-2">
      <StatusIcon status="warning" size={12} />
      {t("php.card.differences", { count: n })}
    </span>
  );
}

const kindLabel = { regular: "", zend: "Zend", pecl: "PECL" } as const;

function ExtensionChip({ e }: { e: ExtensionStatus }) {
  const status =
    e.state === "enabled" || e.state === "built-in"
      ? "ok"
      : e.state === "missing"
        ? "error"
        : "warning";
  const note =
    e.state === "built-in"
      ? getT()("php.card.builtIn")
      : e.state === "built-in-with-line"
        ? getT()("php.card.builtInWithLine")
        : kindLabel[e.kind];
  return (
    <li
      className={cn(
        "flex items-center gap-2 text-body",
        e.state === "missing" && "text-critical",
      )}
      title={note || undefined}
    >
      <StatusIcon status={status} size={12} />
      <span className="truncate">
        {e.name}
        {e.file !== e.name && <span className="text-fg-2"> ({e.file})</span>}
      </span>
      {note && <span className="truncate text-caption text-fg-3">{note}</span>}
    </li>
  );
}

function ProfileRows({ report }: { report: BuildReport }) {
  const t = useT();
  const ok = report.extensions.filter((e) => e.state === "enabled" || e.state === "built-in").length;
  return (
    <>
      <div className="border-t border-divider py-3 pe-4 ps-[52px]">
        <div className="flex items-baseline gap-4">
          <span className="flex-1 text-body">{t("php.card.profileExtensions")}</span>
          <span className="text-caption text-fg-2">
            {t("php.card.activeOf", { ok, total: report.extensions.length })}
          </span>
        </div>
        <ul className="mt-2 grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-4 gap-y-1">
          {report.extensions.map((e) => (
            <ExtensionChip key={e.name} e={e} />
          ))}
        </ul>
        <div className="mt-2 text-caption text-fg-2">
          {t("php.card.outside", { list: report.extra.length ? report.extra.join(", ") : t("php.card.outsideNone") })}
        </div>
      </div>
      <div className="border-t border-divider py-3 pe-4 ps-[52px]">
        <div className="text-body">{t("php.card.settingsDiffer")}</div>
        {report.deviations.length === 0 ? (
          <div className="text-caption text-fg-2">{t("php.card.none")}</div>
        ) : (
          <ul className="mt-1 flex flex-col gap-1">
            {report.deviations.map((d, i) => (
              <li key={i} className="flex items-center gap-2 text-body">
                <StatusIcon status="warning" size={12} />
                <span className="selectable text-mono">{deviationText(d)}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </>
  );
}
