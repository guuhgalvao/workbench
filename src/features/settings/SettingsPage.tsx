import { useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  type AppSettings,
  getAppSettings,
  setAppSettings,
  setLanguageSetting,
  setThemeSetting,
} from "../../lib/api";
import { LANGUAGES, nativeName, setLanguage, settingLanguage, systemLanguage, Trans, useT } from "../../lib/i18n";
import { formatNumber } from "../../lib/format";
import { setAccentMode, setThemeMode, type ThemeMode } from "../../lib/theme";
import { type Autostart, getAppInfo, getAutostart, setAutostart } from "./api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { InfoBar, PageHeader, SettingsCard, SettingsGroup } from "../../components/Settings";
import { RootGroup } from "./RootGroup";
import { TerminalGroup } from "./TerminalGroup";
import { TransferGroup } from "../transfer/TransferGroup";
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
import { Switch } from "../../components/ui/switch";

type Replace = { on: boolean } | null;

const MONO = <span className="text-mono" />;
const PATH = <span className="selectable text-mono" />;

export function SettingsPage() {
  const qc = useQueryClient();
  const auto = useQuery({ queryKey: ["autostart"], queryFn: getAutostart });
  const info = useQuery({ queryKey: ["app-info"], queryFn: getAppInfo });
  const set = useMutation({
    mutationFn: ({ on, replace }: { on: boolean; replace: boolean }) => setAutostart(on, replace),
    onSuccess: (a) => qc.setQueryData<Autostart>(["autostart"], a),
  });
  const settings = useQuery({ queryKey: ["app-settings"], queryFn: getAppSettings });
  const setAccent = useMutation({
    mutationFn: (system: boolean) => setAppSettings(system ? "system" : "brand"),
    onSuccess: (s) => {
      qc.setQueryData<AppSettings>(["app-settings"], s);
      setAccentMode(s.accent);
    },
  });
  const setLang = useMutation({
    mutationFn: (language: string) => setLanguageSetting(language),
    onSuccess: (s) => {
      qc.setQueryData<AppSettings>(["app-settings"], s);
      void setLanguage(settingLanguage(s.language));
    },
  });
  const setTheme = useMutation({
    mutationFn: (theme: ThemeMode) => setThemeSetting(theme),
    onSuccess: (s) => {
      qc.setQueryData<AppSettings>(["app-settings"], s);
      setThemeMode(s.theme ?? "system");
    },
  });
  const t = useT();
  const [confirm, setConfirm] = useState<Replace>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);

  const a = auto.data;
  const on = a?.state === "on";
  return (
    <>
      <PageHeader />
      <div className="flex flex-col gap-1 pb-10">
        {info.data?.test && (
          <div className="mt-3">
            <InfoBar status="warning" title={t("settings.test.title")}>
              {t("settings.test.body", { root: info.data.root })}
            </InfoBar>
          </div>
        )}
        <SettingsGroup title={t("settings.startup.group")}>
          <SettingsCard
            icon={<FluentIcon glyph={G.power} size={20} />}
            title={t("settings.startup.title")}
            description={t("settings.startup.description")}
          >
            <span className="text-body text-fg-2">{on ? t("common.on") : t("common.off")}</span>
            <Switch
              aria-label={t("settings.startup.title")}
              checked={on}
              disabled={!a || a.state === "other" || set.isPending}
              onCheckedChange={(v) => set.mutate({ on: v, replace: false })}
            />
          </SettingsCard>
          {a?.state === "other" && (
            <InfoBar
              status="warning"
              title={t("settings.startup.other")}
              action={
                <div className="flex gap-2">
                  <Button onClick={() => setConfirm({ on: true })}>{t("settings.startup.useThis")}</Button>
                  <Button onClick={() => setConfirm({ on: false })}>{t("settings.startup.remove")}</Button>
                </div>
              }
            >
              <span className="selectable text-mono">{a.command}</span>
            </InfoBar>
          )}
          {set.isError && (
            <InfoBar status="error" title={t("settings.startup.error")}>
              {String(set.error)}
            </InfoBar>
          )}
          {a && (
            <p className="mt-1 text-caption text-fg-3">
              <Trans
                text={t("settings.startup.where", { key: a.key, exe: a.exe })}
                components={{ mono: MONO, path: PATH }}
              />
            </p>
          )}
        </SettingsGroup>

        <SettingsGroup title={t("settings.appearance.group")}>
          <SettingsCard
            icon={<FluentIcon glyph={G.language} size={20} />}
            title={t("settings.appearance.language")}
            description={t("settings.appearance.languageDescription")}
          >
            <select
              className="textbox"
              aria-label={t("settings.appearance.language")}
              value={settings.data?.language ?? "system"}
              disabled={!settings.data || setLang.isPending}
              onChange={(e) => setLang.mutate(e.target.value)}
            >
              <option value="system">
                {t("settings.appearance.languageSystem", { name: nativeName(systemLanguage()) })}
              </option>
              {LANGUAGES.map((l) => (
                <option key={l} value={l}>
                  {nativeName(l)}
                </option>
              ))}
            </select>
          </SettingsCard>
          <SettingsCard
            icon={<FluentIcon glyph={G.color} size={20} />}
            title={t("settings.appearance.theme")}
            description={t("settings.appearance.themeDescription")}
          >
            <select
              className="textbox"
              aria-label={t("settings.appearance.theme")}
              value={settings.data?.theme ?? "system"}
              disabled={!settings.data || setTheme.isPending}
              onChange={(e) => setTheme.mutate(e.target.value as ThemeMode)}
            >
              <option value="system">{t("settings.appearance.themeSystem")}</option>
              <option value="light">{t("settings.appearance.themeLight")}</option>
              <option value="dark">{t("settings.appearance.themeDark")}</option>
            </select>
          </SettingsCard>
          <SettingsCard
            icon={<FluentIcon glyph={G.sliders} size={20} />}
            title={t("settings.appearance.accent")}
            description={t("settings.appearance.accentDescription")}
          >
            <span className="text-body text-fg-2">
              {settings.data?.accent === "system" ? t("common.on") : t("common.off")}
            </span>
            <Switch
              aria-label={t("settings.appearance.accent")}
              checked={settings.data?.accent === "system"}
              disabled={!settings.data || setAccent.isPending}
              onCheckedChange={(v) => setAccent.mutate(v)}
            />
          </SettingsCard>
          {(setAccent.isError || setLang.isError || setTheme.isError) && (
            <InfoBar status="error" title={t("settings.appearance.error")}>
              {String(setAccent.error ?? setLang.error ?? setTheme.error)}
            </InfoBar>
          )}
        </SettingsGroup>

        <TerminalGroup />

        <RootGroup />

        <TransferGroup />

        <SettingsGroup title={t("settings.about.group")}>
          <SettingsCard
            icon={<img src="/mark.svg" alt="" className="size-5" />}
            title="Workbench"
            description={info.data ? t("settings.about.version", { version: info.data.version }) : "…"}
          />
          <SettingsCard
            icon={<FluentIcon glyph={G.folder} size={20} />}
            title={t("settings.about.root")}
            description={<span className="selectable text-mono">{info.data?.root ?? "…"}</span>}
          />
          <SettingsCard
            icon={<FluentIcon glyph={G.info} size={20} />}
            title={t("settings.about.open")}
            description={t("settings.about.openDescription")}
          >
            <span className="text-body text-fg-2">
              {info.data?.last_open_ms != null ? t("settings.about.ms", { ms: formatNumber(info.data.last_open_ms) }) : "—"}
            </span>
          </SettingsCard>
        </SettingsGroup>
      </div>

      <Dialog open={confirm !== null} onOpenChange={(o) => !o && setConfirm(null)}>
        <DialogContent
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            cancelRef.current?.focus();
          }}
        >
          <DialogBody>
            <DialogTitle>
              {confirm?.on ? t("settings.startup.dialog.replaceTitle") : t("settings.startup.dialog.removeTitle")}
            </DialogTitle>
            <DialogDescription>
              <Trans
                text={t("settings.startup.dialog.today", { command: a?.state === "other" ? a.command : "" })}
                components={{ path: PATH }}
              />{" "}
              {confirm?.on ? (
                <Trans
                  text={t("settings.startup.dialog.replaceBody", { exe: a?.exe ?? "" })}
                  components={{ path: PATH }}
                />
              ) : (
                t("settings.startup.dialog.removeBody")
              )}
            </DialogDescription>
          </DialogBody>
          <DialogFooter>
            <Button
              variant="accent"
              onClick={() => {
                if (confirm) set.mutate({ on: confirm.on, replace: true });
                setConfirm(null);
              }}
            >
              {confirm?.on ? t("settings.startup.dialog.replace") : t("settings.startup.remove")}
            </Button>
            <DialogClose asChild>
              <Button ref={cancelRef}>{t("common.actions.cancel")}</Button>
            </DialogClose>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
