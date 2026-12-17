// Extensions: the profile against every installed build (grid), and for
// one build every extension of ext\ with an on/off switch and "Aplicar
// perfil". Every change goes through the php.ini dialog (diff, backup).
import { useState } from "react";
import { useQueries, useQuery } from "@tanstack/react-query";

import { type Build, getState } from "../../lib/api";
import { getT, type TextKey, useT } from "../../lib/i18n";
import { type ExtensionStatus, type ExtInfo, getBuildDetails, getExtensions } from "./api";
import { cn } from "../../lib/utils";
import { FluentIcon, G } from "../../components/FluentIcon";
import {
  type Column,
  DataTable,
  EmptyState,
  InfoBar,
  LoadingState,
  PageHeader,
  Segmented,
  SettingsCard,
  SettingsGroup,
  SettingsList,
  SettingsListRow,
} from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { Switch } from "../../components/ui/switch";
import { IniEditDialog, type IniRequest } from "../../components/VersionDialogs";

const cellStatus: Record<ExtensionStatus["state"], "ok" | "warning" | "error"> = {
  enabled: "ok",
  "built-in": "ok",
  "built-in-with-line": "warning",
  missing: "error",
};

const cellTitle: Record<ExtensionStatus["state"], TextKey> = {
  enabled: "php.extensions.cell.enabled",
  "built-in": "php.extensions.cell.builtIn",
  "built-in-with-line": "php.extensions.cell.builtInWithLine",
  missing: "php.extensions.cell.missing",
};

function shortVersion(v: string) {
  return v.replace(/-\d+$/, "");
}

type Row = { name: string; kind: ExtensionStatus["kind"] };

/** Profile extensions × installed builds. */
function ProfileGrid({ builds }: { builds: Build[] }) {
  const t = useT();
  const details = useQueries({
    queries: builds.map((b) => ({
      queryKey: ["build-details", b.name],
      queryFn: () => getBuildDetails(b.name),
    })),
  });
  const first = details.find((d) => d.data?.report)?.data?.report;
  if (!first)
    return details.some((d) => d.isPending) ? (
      <LoadingState cards={1} />
    ) : (
      <EmptyState glyph={G.info} title={t("php.extensions.noProfileData")} />
    );
  const columns: Column<Row>[] = [
    {
      key: "name",
      header: t("php.extensions.extension"),
      rowHeader: true,
      cell: (e) => (
        <>
          {e.name}
          {e.kind !== "regular" && (
            <span className="ms-2 text-caption text-fg-3">{e.kind === "pecl" ? "PECL" : "Zend"}</span>
          )}
        </>
      ),
    },
    ...builds.map(
      (b, i): Column<Row> => ({
        key: b.name,
        header: <span title={b.name}>{shortVersion(b.version)}</span>,
        align: "center",
        cell: (e) => {
          const s = details[i].data?.report?.extensions.find((x) => x.name === e.name);
          return s ? (
            <span
              title={`${s.file}: ${t(cellTitle[s.state])}`}
              aria-label={`${s.file}: ${t(cellTitle[s.state])}`}
              className="inline-flex"
            >
              <StatusIcon status={cellStatus[s.state]} size={12} />
            </span>
          ) : (
            <span className="text-fg-3">…</span>
          );
        },
      }),
    ),
  ];
  return (
    <DataTable
      caption={t("php.extensions.grid")}
      columns={columns}
      rows={first.extensions.map((e) => ({ name: e.name, kind: e.kind }))}
      rowKey={(e) => e.name}
    />
  );
}

const STATE: Record<ExtInfo["state"], TextKey> = {
  enabled: "php.extensions.state.enabled",
  disabled: "php.extensions.state.disabled",
  "built-in": "php.extensions.state.builtIn",
  broken: "php.extensions.state.broken",
  unavailable: "php.extensions.state.unavailable",
};

function stateLine(e: ExtInfo) {
  const t = getT();
  const offProfile = e.profile && e.state === "disabled";
  const note =
    e.override !== null
      ? t(e.override ? "php.extensions.overrideOn" : "php.extensions.overrideOff")
      : offProfile
        ? t("php.extensions.profileWantsOn")
        : !e.profile && e.state === "enabled"
          ? t("php.extensions.outsideProfile")
          : "";
  return note ? `${t(STATE[e.state])} · ${note}` : t(STATE[e.state]);
}

function ExtRow({ e, onToggle }: { e: ExtInfo; onToggle: (on: boolean) => void }) {
  const t = useT();
  const on = e.state === "enabled" || e.state === "built-in" || e.state === "broken";
  const canToggle = e.state === "enabled" || e.state === "disabled" || e.state === "broken";
  const offProfile = e.profile && e.state === "disabled";
  return (
    <SettingsListRow
      title={
        <span className="flex items-center gap-2">
          {e.name}
          {e.profile && <span className="text-caption text-accent-fg">{t("php.extensions.profileTag")}</span>}
          {e.zend && <span className="text-caption text-fg-3">Zend</span>}
        </span>
      }
      description={
        <span className={cn((e.state === "broken" || (offProfile && e.override === null)) && "text-caution")}>
          {stateLine(e)}
        </span>
      }
    >
      <Switch
        checked={on}
        disabled={!canToggle}
        aria-label={t(on ? "php.extensions.turnOff" : "php.extensions.turnOn", { name: e.name })}
        onCheckedChange={(v) => onToggle(v)}
      />
    </SettingsListRow>
  );
}

function BuildExtensions({ build, onEdit }: { build: Build; onEdit: (r: IniRequest) => void }) {
  const t = useT();
  const q = useQuery({
    queryKey: ["extensions", build.name],
    queryFn: () => getExtensions(build.name),
  });
  const list = q.data?.extensions ?? [];
  const profile = list.filter((e) => e.profile);
  const others = list.filter((e) => !e.profile);
  return (
    <>
      <SettingsCard
        icon={<FluentIcon glyph={G.settings} size={20} />}
        title={t("php.extensions.applyTitle", { version: build.version })}
        description={t("php.extensions.applyDescription")}
      >
        <Button variant="accent" onClick={() => onEdit({ name: build.name, action: { kind: "apply-profile" } })}>
          {t("php.extensions.apply")}
        </Button>
      </SettingsCard>
      {q.isPending && <LoadingState cards={2} />}
      {q.isError && (
        <InfoBar status="error" title={t("php.extensions.readFailed")} detail={String(q.error)} />
      )}
      {q.data?.profile_error && (
        <InfoBar status="warning" title={t("php.extensions.profileFailed")} detail={q.data.profile_error} />
      )}
      {[
        { title: t("php.extensions.fromProfile"), items: profile },
        { title: t("php.extensions.others"), items: others },
      ].map(
        (g) =>
          g.items.length > 0 && (
            <div key={g.title}>
              <h3 className="mt-3 mb-1 text-caption text-fg-2">{g.title}</h3>
              <SettingsList label={g.title}>
                {g.items.map((e) => (
                  <ExtRow
                    key={e.name}
                    e={e}
                    onToggle={(on) => onEdit({ name: build.name, action: { kind: "toggle", ext: e.name, on } })}
                  />
                ))}
              </SettingsList>
            </div>
          ),
      )}
    </>
  );
}

export function ExtensionsPage({ onShowProfile }: { onShowProfile: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const builds = state.data?.builds ?? [];
  const [picked, setPicked] = useState<string | null>(null);
  const [edit, setEdit] = useState<IniRequest>(null);
  const current = builds.find((b) => b.name === picked) ?? builds.find((b) => b.active) ?? builds[0];

  return (
    <>
      <PageHeader
        subtitle={t("php.extensions.subtitle")}
        commands={
          <CommandBar
            primary={[{ label: t("php.extensions.editProfile"), glyph: G.sliders, onClick: onShowProfile }]}
          />
        }
      />
      <div className="flex flex-col gap-1 pb-10">
        {state.isPending && <LoadingState />}
        {state.isSuccess && builds.length === 0 && (
          <EmptyState glyph={G.info} title={t("php.page.none")} />
        )}
        {builds.length > 0 && (
          <>
            <SettingsGroup title={t("php.extensions.gridTitle")}>
              <ProfileGrid builds={builds} />
            </SettingsGroup>
            <SettingsGroup title={t("php.extensions.ofVersion")}>
              <div className="mb-1">
                <Segmented
                  label={t("php.extensions.ofVersion")}
                  options={builds.map((b) => ({ value: b.name, label: `PHP ${b.version}` }))}
                  value={current?.name ?? ""}
                  onChange={setPicked}
                />
              </div>
              {current && <BuildExtensions build={current} onEdit={setEdit} />}
            </SettingsGroup>
          </>
        )}
      </div>
      <IniEditDialog req={edit} onClose={() => setEdit(null)} />
    </>
  );
}
