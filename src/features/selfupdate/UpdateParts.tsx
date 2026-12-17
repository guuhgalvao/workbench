// Settings > About: the version, looking for a new one, the channel and going
// back; and the bar of the dashboard, which appears only when there is
// something to say.
import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { ProgressBar } from "../../components/Downloads";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar, SettingsCard } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { Switch } from "../../components/ui/switch";
import { formatDate, formatDateTime } from "../../lib/format";
import { useT } from "../../lib/i18n";
import { stagePercent, stageText } from "../../lib/stages";
import {
  checkSelfUpdate,
  dismissSelfUpdate,
  setSelfUpdateSettings,
  type UpdateChannel,
  type UpdateView,
  useSelfUpdate,
} from "./api";
import { NewsDialog, UpdateDialog } from "./UpdateDialog";

/** How the last swap ended, or why one did not start. */
function ResultBar({ v }: { v: UpdateView }) {
  const t = useT();
  const [news, setNews] = useState(false);
  const dismiss = useMutation({ mutationFn: dismissSelfUpdate });
  const { last } = v;
  if (v.error)
    return (
      <InfoBar status="error" title={t("settings.update.failed")} detail={v.error} onDismiss={() => dismiss.mutate()} />
    );
  if (!last) return null;
  if (last.phase !== "done")
    return (
      <InfoBar
        status="error"
        title={t(last.phase === "reverted" ? "settings.update.reverted" : "settings.update.abandoned", { version: last.to })}
        detail={last.error ?? undefined}
        onDismiss={() => dismiss.mutate()}
      />
    );
  return (
    <>
      <InfoBar
        status="ok"
        title={t(last.kind === "update" ? "settings.update.done" : "settings.update.wentBack", { version: last.to })}
        action={
          last.notes.trim() ? <Button onClick={() => setNews(true)}>{t("settings.update.news")}</Button> : undefined
        }
        onDismiss={() => dismiss.mutate()}
      />
      <NewsDialog open={news} onClose={() => setNews(false)} version={last.to} notes={last.notes} />
    </>
  );
}

/** The download and the stop of the services, while they happen. */
function BusyBar({ v }: { v: UpdateView }) {
  const t = useT();
  const { busy } = v;
  if (!busy || busy.kind === "checking") return null;
  const stage = busy.kind === "preparing" ? busy.stage : null;
  return (
    <div
      role="status"
      className="flex flex-col gap-2 rounded-control border border-card-stroke bg-card px-4 py-3"
    >
      <span className="text-body-strong">{t("settings.update.updating", { version: busy.to })}</span>
      <span className="text-body text-fg-2">
        {busy.kind === "stopping"
          ? t("settings.update.stopping")
          : stage?.stage === "checking"
            ? t("settings.update.verifying")
            : stageText(stage)}
      </span>
      <ProgressBar value={stage ? stagePercent(stage) : null} />
    </div>
  );
}

/** The bar at the top of the dashboard. */
export function UpdateBar() {
  const t = useT();
  const v = useSelfUpdate().data;
  const [asked, setAsked] = useState<string | null | undefined>(undefined);
  if (!v) return null;
  return (
    <>
      <ResultBar v={v} />
      <BusyBar v={v} />
      {v.available && !v.busy && (
        <InfoBar
          status="info"
          title={t("settings.update.available", { version: v.available.version })}
          action={<Button onClick={() => setAsked(v.available?.version)}>{t("settings.update.see")}</Button>}
        />
      )}
      <UpdateDialog version={asked} onClose={() => setAsked(undefined)} />
    </>
  );
}

/** The cards of Settings > About. */
export function UpdateCards() {
  const t = useT();
  const qc = useQueryClient();
  const v = useSelfUpdate().data;
  const [asked, setAsked] = useState<string | null | undefined>(undefined);
  const check = useMutation({ mutationFn: checkSelfUpdate, onSuccess: (d) => qc.setQueryData(["self-update"], d) });
  const save = useMutation({
    mutationFn: ({ auto, channel }: { auto: boolean; channel: UpdateChannel }) => setSelfUpdateSettings(auto, channel),
    onSuccess: (d) => qc.setQueryData(["self-update"], d),
  });
  const checking = check.isPending || v?.busy?.kind === "checking";
  const working = !!v?.busy && v.busy.kind !== "checking";
  const a = v?.available;

  return (
    <>
      {v && <ResultBar v={v} />}
      {v && <BusyBar v={v} />}
      <SettingsCard
        icon={<img src="/mark.svg" alt="" className="size-5" />}
        title="Workbench"
        description={
          v ? (
            <>
              {t("settings.about.version", { version: v.current })}
              {" · "}
              {a
                ? t("settings.update.newer", { version: a.version, date: formatDate(`${a.date}T12:00:00`) })
                : v.checkedAt
                  ? t("settings.update.latest", { when: formatDateTime(v.checkedAt) })
                  : t("settings.update.never")}
            </>
          ) : (
            "…"
          )
        }
      >
        <Button disabled={!v || checking || working} onClick={() => check.mutate()}>
          {checking ? t("settings.update.checking") : t("settings.update.check")}
        </Button>
        {a && (
          <Button variant="accent" disabled={working} onClick={() => setAsked(a.version)}>
            {t("settings.update.see")}
          </Button>
        )}
      </SettingsCard>
      {(check.isError || save.isError) && (
        <InfoBar
          status="error"
          title={t(check.isError ? "settings.update.checkFailed" : "settings.appearance.error")}
          detail={String(check.error ?? save.error)}
          onDismiss={() => {
            check.reset();
            save.reset();
          }}
        />
      )}
      <SettingsCard
        icon={<FluentIcon glyph={G.sync} size={20} />}
        title={t("settings.update.auto")}
        description={t("settings.update.autoDescription")}
      >
        <span className="text-body text-fg-2">{v?.auto ? t("common.on") : t("common.off")}</span>
        <Switch
          aria-label={t("settings.update.auto")}
          checked={v?.auto ?? false}
          disabled={!v || save.isPending}
          onCheckedChange={(auto) => v && save.mutate({ auto, channel: v.channel })}
        />
      </SettingsCard>
      <SettingsCard
        icon={<FluentIcon glyph={G.sliders} size={20} />}
        title={t("settings.update.channel")}
        description={t("settings.update.channelDescription")}
      >
        <select
          className="textbox"
          aria-label={t("settings.update.channel")}
          value={v?.channel ?? "stable"}
          disabled={!v || save.isPending}
          onChange={(e) => v && save.mutate({ auto: v.auto, channel: e.target.value as UpdateChannel })}
        >
          <option value="stable">{t("settings.update.stable")}</option>
          <option value="pre">{t("settings.update.pre")}</option>
        </select>
      </SettingsCard>
      {v?.rollback && (
        <SettingsCard
          icon={<FluentIcon glyph={G.undo} size={20} />}
          title={t("settings.update.rollback")}
          description={t("settings.update.rollbackDescription", { version: v.rollback })}
        >
          <Button disabled={working} onClick={() => setAsked(null)}>
            {t("settings.update.goBack")}
          </Button>
        </SettingsCard>
      )}
      <UpdateDialog version={asked} onClose={() => setAsked(undefined)} />
    </>
  );
}
