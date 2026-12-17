// The settings of the user's Git on the Git page (phase 18): identity,
// defaults, credentials and the signing of commits. Every change opens the
// diff dialog first; the value that Git uses is shown with where it comes from.
import { useEffect, useState } from "react";

import { InfoBar, MoreMenu, Segmented, SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { Switch } from "../../components/ui/switch";
import { useT, type TextKey } from "../../lib/i18n";
import type { ConfigView, KeyState, SshKey } from "./api";
import { planGitConfig } from "./api";
import type { PlanRequest } from "./GitPlanDialog";

type Ask = (req: Omit<PlanRequest, "id">) => void;

const state = (v: ConfigView, key: string): KeyState | undefined => v.keys.find((k) => k.key === key);

function originText(t: ReturnType<typeof useT>, k: KeyState | undefined): string {
  if (!k || k.effective === null) return t("git.origin.none");
  const where = k.origin === "global" ? "git.origin.global" : k.origin === "workbench" ? "git.origin.workbench" : "git.origin.other";
  return t(where as TextKey);
}

/** A value changed in the global `.gitconfig`; the diff dialog asks first. */
function change(ask: Ask, title: string, changes: { key: string; value: string | null }[]) {
  ask({ title, plan: () => planGitConfig("global", changes) });
}

function TextRow({
  v,
  keyName,
  title,
  description,
  placeholder,
  ask,
}: {
  v: ConfigView;
  keyName: string;
  title: string;
  description: string;
  placeholder?: string;
  ask: Ask;
}) {
  const t = useT();
  const k = state(v, keyName);
  const saved = k?.global ?? "";
  const [draft, setDraft] = useState(saved);
  useEffect(() => setDraft(saved), [saved]);
  const dirty = draft.trim() !== saved;
  return (
    <SettingsCard
      title={title}
      description={
        <>
          {description} · {originText(t, k)}
          {k?.effective && k.origin !== "global" ? ` (${k.effective})` : ""}
        </>
      }
    >
      <input
        className="textbox w-64"
        value={draft}
        placeholder={placeholder ?? k?.effective ?? ""}
        aria-label={title}
        spellCheck={false}
        onChange={(e) => setDraft(e.target.value)}
      />
      <Button
        disabled={!dirty}
        onClick={() => change(ask, title, [{ key: keyName, value: draft.trim() === "" ? null : draft.trim() }])}
      >
        {t("git.config.save")}
      </Button>
      <MoreMenu
        items={[
          {
            label: t("git.config.useDefault"),
            disabled: k?.global == null,
            onSelect: () => change(ask, title, [{ key: keyName, value: null }]),
          },
        ]}
      />
    </SettingsCard>
  );
}

function ChoiceKey({
  v,
  keyName,
  title,
  description,
  ask,
}: {
  v: ConfigView;
  keyName: string;
  title: string;
  description: string;
  ask: Ask;
}) {
  const t = useT();
  const k = state(v, keyName);
  const choices = k?.choices ?? [];
  return (
    <SettingsCard
      title={title}
      description={
        <>
          {description} · {originText(t, k)}
        </>
      }
    >
      <Segmented
        label={title}
        value={k?.effective ?? ""}
        options={choices.map((c) => ({ value: c, label: c }))}
        onChange={(c) => change(ask, title, [{ key: keyName, value: c }])}
      />
      <MoreMenu
        items={[
          {
            label: t("git.config.useDefault"),
            disabled: k?.global == null,
            onSelect: () => change(ask, title, [{ key: keyName, value: null }]),
          },
        ]}
      />
    </SettingsCard>
  );
}

export function GitConfigGroups({ v, keys, ask }: { v: ConfigView; keys: SshKey[]; ask: Ask }) {
  const t = useT();
  const email = state(v, "user.email")?.effective ?? null;
  const name = state(v, "user.name")?.effective ?? null;
  return (
    <>
      <SettingsGroup title={t("git.identity.title")}>
        {(!name || !email) && <InfoBar status="warning" title={t("git.identity.missing")} />}
        <TextRow v={v} keyName="user.name" title={t("git.identity.name")} description={t("git.identity.nameHint")} ask={ask} />
        <TextRow v={v} keyName="user.email" title={t("git.identity.email")} description={t("git.identity.emailHint")} ask={ask} />
      </SettingsGroup>

      <SettingsGroup title={t("git.defaults.title")}>
        <TextRow
          v={v}
          keyName="init.defaultBranch"
          title={t("git.defaults.branch")}
          description={t("git.defaults.branchHint")}
          placeholder="main"
          ask={ask}
        />
        <ChoiceKey v={v} keyName="core.autocrlf" title={t("git.defaults.autocrlf")} description={t("git.defaults.autocrlfHint")} ask={ask} />
        <TextRow
          v={v}
          keyName="core.editor"
          title={t("git.defaults.editor")}
          description={t("git.defaults.editorHint")}
          placeholder="code --wait"
          ask={ask}
        />
        <ChoiceKey v={v} keyName="pull.rebase" title={t("git.defaults.pullRebase")} description={t("git.defaults.pullRebaseHint")} ask={ask} />
      </SettingsGroup>

      <SettingsGroup title={t("git.credentials.title")}>
        <SettingsCard
          title={t("git.credentials.helper")}
          description={
            v.credentialHelpers.length > 0
              ? t("git.credentials.helperIs", { name: v.credentialHelpers.join(", ") })
              : t("git.credentials.none")
          }
        />
        <SettingsCard
          title={t("git.credentials.ssl")}
          description={t("git.credentials.sslIs", { name: v.sslBackend ?? "?" })}
        />
      </SettingsGroup>

      <SigningCard v={v} keys={keys} ask={ask} />
    </>
  );
}

/** Commits signed with an SSH key: `gpg.format`, `user.signingKey` and
 *  `commit.gpgSign` together, in one diff. */
function SigningCard({ v, keys, ask }: { v: ConfigView; keys: SshKey[]; ask: Ask }) {
  const t = useT();
  const on = state(v, "commit.gpgSign")?.effective === "true" && state(v, "gpg.format")?.effective === "ssh";
  const current = state(v, "user.signingKey")?.effective ?? "";
  const toPath = (p: string) => p.replace(/\\/g, "/");
  const [pick, setPick] = useState(current || (keys[0] ? toPath(keys[0].publicPath) : ""));
  useEffect(() => {
    if (current) setPick(current);
  }, [current]);
  return (
    <SettingsGroup title={t("git.signing.title")}>
      <SettingsCard title={t("git.signing.sign")} description={t("git.signing.signHint")}>
        {keys.length > 0 && (
          <select
            className="textbox w-56"
            aria-label={t("git.signing.key")}
            value={pick}
            onChange={(e) => setPick(e.target.value)}
          >
            {keys.map((k) => (
              <option key={k.name} value={toPath(k.publicPath)}>
                {k.name}
              </option>
            ))}
          </select>
        )}
        <Switch
          aria-label={t("git.signing.sign")}
          checked={on}
          disabled={keys.length === 0}
          onCheckedChange={(next) =>
            change(
              ask,
              t("git.signing.sign"),
              next
                ? [
                    { key: "gpg.format", value: "ssh" },
                    { key: "user.signingKey", value: pick },
                    { key: "commit.gpgSign", value: "true" },
                  ]
                : [
                    { key: "commit.gpgSign", value: null },
                    { key: "user.signingKey", value: null },
                    { key: "gpg.format", value: null },
                  ],
            )
          }
        />
      </SettingsCard>
      {keys.length === 0 && <p className="text-caption text-fg-2">{t("git.signing.needKey")}</p>}
    </SettingsGroup>
  );
}
