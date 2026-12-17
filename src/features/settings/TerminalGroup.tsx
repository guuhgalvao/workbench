// Settings > Terminal (phase 22): the hook of each PowerShell, with the diff of
// the block before the profile is written.
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useT } from "../../lib/i18n";
import { G, FluentIcon } from "../../components/FluentIcon";
import { InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { DiffView } from "../../components/VersionDialogs";
import {
  applyShellHook,
  getShellHook,
  type HookAction,
  type HostState,
  planShellHook,
} from "./api";

type Ask = { action: HookAction; host: HostState };

export function TerminalGroup() {
  const t = useT();
  const hook = useQuery({ queryKey: ["shell-hook"], queryFn: getShellHook });
  const [ask, setAsk] = useState<Ask | null>(null);
  const hosts = (hook.data?.hosts ?? []).filter((h) => h.found || h.installed);
  const outdated = (h: HostState) => h.installed && (!h.current || hook.data?.scriptState !== "current");

  return (
    <SettingsGroup title={t("settings.terminal.group")}>
      <p className="text-body text-fg-2">{t("settings.terminal.description")}</p>
      {hosts.map((h) => (
        <div key={h.host} className="flex flex-col gap-1">
          <SettingsCard
            icon={<FluentIcon glyph={G.terminal} size={20} />}
            title={h.name}
            description={
              <>
                {t(
                  !h.installed
                    ? "settings.terminal.notInstalled"
                    : outdated(h)
                      ? "settings.terminal.outdated"
                      : "settings.terminal.installed",
                )}
                {" · "}
                <span className="selectable">{h.profile}</span>
              </>
            }
          >
            {(!h.installed || outdated(h)) && (
              <Button onClick={() => setAsk({ action: "install", host: h })}>
                {t(h.installed ? "settings.terminal.update" : "settings.terminal.install")}
              </Button>
            )}
            {h.installed && !outdated(h) && (
              <Button onClick={() => setAsk({ action: "remove", host: h })}>{t("settings.terminal.remove")}</Button>
            )}
          </SettingsCard>
          {h.blocked && (
            <InfoBar status="warning" title={t("settings.terminal.blocked", { policy: h.policy })} />
          )}
          {h.promptAfter && <InfoBar status="warning" title={t("settings.terminal.promptAfter")} />}
        </div>
      ))}
      {hook.isError && (
        <InfoBar status="error" title={t("settings.terminal.failed")} detail={String(hook.error)} />
      )}
      <p className="text-caption text-fg-3">{t("settings.terminal.others")}</p>
      {ask && <HookDialog key={`${ask.action}-${ask.host.host}`} ask={ask} onClose={() => setAsk(null)} />}
    </SettingsGroup>
  );
}

function HookDialog({ ask, onClose }: { ask: Ask; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const install = ask.action === "install";
  const plan = useQuery({
    queryKey: ["shell-hook-plan", ask.action, ask.host.host],
    queryFn: () => planShellHook(ask.action, ask.host.host),
    gcTime: 0,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: () => applyShellHook(ask.action, ask.host.host, plan.data!.check),
    onSuccess: async () => {
      await qc.invalidateQueries({ queryKey: ["shell-hook"] });
      onClose();
    },
  });
  const error = plan.error ?? apply.error;
  return (
    <ConfirmDialog
      open
      onClose={onClose}
      title={t(install ? "settings.terminal.installTitle" : "settings.terminal.removeTitle", {
        name: ask.host.name,
      })}
      description={t("settings.terminal.dialog", { path: ask.host.profile })}
      confirm={t(install ? "settings.terminal.confirmInstall" : "settings.terminal.confirmRemove")}
      onConfirm={() => apply.mutate()}
      canConfirm={!!plan.data?.changed}
      busy={apply.isPending}
    >
      {plan.data?.profiles.map((p) => (
        <DiffView key={p.host} hunks={p.hunks} what={p.path} />
      ))}
      {error && <InfoBar status="error" title={t("settings.terminal.failed")} detail={String(error)} />}
    </ConfirmDialog>
  );
}
