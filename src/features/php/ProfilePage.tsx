// "Perfil do PHP": the profile (etc\php\profile.json) edited as a draft:
// the common settings with their own fields, the other settings, the
// extensions of the profile (add and remove), the lines kept commented and
// the overrides of each build. "Salvar…" and "Salvar e aplicar a todas…"
// show the plan of the core first (ProfileDialogs.tsx).
import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";

import type { Deviation } from "../doctor/api";
import {
  checkProfileDraft,
  type Draft,
  getProfile,
  type Issue,
  type Known,
  planMigration,
  type ProfileView,
} from "./api";
import { KNOWN_KEYS, isOn, settingGroups, splitSize, timeZones, type SettingInfo } from "./settings";
import { buildLabel, issueText, overrideText } from "./text";
import { Trans, useT } from "../../lib/i18n";
import { cn } from "../../lib/utils";
import { FluentIcon, G } from "../../components/FluentIcon";
import {
  type Column,
  DataTable,
  InfoBar,
  LoadingState,
  PageHeader,
  SettingsGroup,
  StickyBar,
} from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { Switch } from "../../components/ui/switch";
import { IniEditDialog, type IniRequest } from "../../components/VersionDialogs";
import {
  AddExtensionDialog,
  ApplyAllDialog,
  MigrationDialog,
  SaveDialog,
  type ApplyAllRequest,
} from "./ProfileDialogs";

/** The draft survives switching pages while the window is open. */
let keptDraft: { base: string; draft: Draft } | null = null;

function same(a: Draft, b: Draft) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function shortVersion(v: string) {
  return v.replace(/-\d+$/, "");
}

/** How many things the draft changes (settings, extensions, comments). */
function changeCount(base: Draft, d: Draft) {
  const keys = new Set([...Object.keys(base.settings), ...Object.keys(d.settings)]);
  let n = 0;
  for (const k of keys) if (base.settings[k] !== d.settings[k]) n++;
  const a = new Set(base.extensions);
  const b = new Set(d.extensions);
  for (const e of a) if (!b.has(e)) n++;
  for (const e of b) if (!a.has(e)) n++;
  const c1 = new Set(base.commentOut);
  const c2 = new Set(d.commentOut);
  for (const e of c1) if (!c2.has(e)) n++;
  for (const e of c2) if (!c1.has(e)) n++;
  return n;
}

// ----------------------------------------------------------------- fields

function Row({
  title,
  keyName,
  description,
  notes,
  children,
}: {
  title: string;
  keyName?: string;
  description?: string;
  notes?: { text: string; tone?: "warning" | "error" }[];
  children: React.ReactNode;
}) {
  return (
    <div className="flex min-h-12 flex-col gap-1 border-t border-divider px-4 py-2.5 first:border-t-0">
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <div className="text-body">
            {title}
            {keyName && <span className="ms-2 text-caption text-mono text-fg-3">{keyName}</span>}
          </div>
          {description && <div className="text-caption text-fg-2">{description}</div>}
        </div>
        <div className="flex shrink-0 items-center gap-2">{children}</div>
      </div>
      {notes?.map((n, i) => (
        <div
          key={i}
          className={cn(
            "text-caption",
            n.tone === "error" ? "text-critical" : n.tone === "warning" ? "text-caution" : "text-fg-2",
          )}
        >
          {n.text}
        </div>
      ))}
    </div>
  );
}

function SizeField({
  value,
  onChange,
  allowUnlimited,
  invalid,
}: {
  value: string;
  onChange: (v: string) => void;
  allowUnlimited: boolean;
  invalid: boolean;
}) {
  const t = useT();
  const unlimited = value.trim() === "-1";
  const { n, unit } = splitSize(unlimited ? "" : value);
  return (
    <>
      {allowUnlimited && (
        <label className="flex items-center gap-2 text-body text-fg-2">
          <input
            type="checkbox"
            checked={unlimited}
            onChange={(e) => onChange(e.target.checked ? "-1" : "128M")}
          />
          {t("php.profile.unlimited")}
        </label>
      )}
      <input
        className="textbox w-24 text-end"
        inputMode="numeric"
        value={n}
        disabled={unlimited}
        aria-invalid={invalid}
        onChange={(e) => onChange(`${e.target.value.trim()}${unit}`)}
      />
      <select
        className="textbox w-16"
        value={unit}
        disabled={unlimited}
        onChange={(e) => onChange(`${n}${e.target.value}`)}
      >
        <option value="">B</option>
        <option value="K">KB</option>
        <option value="M">MB</option>
        <option value="G">GB</option>
      </select>
    </>
  );
}

function KnownField({
  info,
  known,
  value,
  fallback,
  invalid,
  onChange,
}: {
  info: SettingInfo;
  known: Known;
  value: string | undefined;
  fallback: string | undefined;
  invalid: boolean;
  onChange: (v: string) => void;
}) {
  const t = useT();
  const v = value ?? "";
  switch (known.kind) {
    case "bool": {
      const cur = value ?? fallback ?? "";
      // Keep the style of the file: 1/0 stays 1/0, On/Off stays On/Off.
      const numeric = /^[01]$/.test(cur.trim());
      return (
        <Switch
          checked={isOn(cur)}
          aria-label={info.label}
          onCheckedChange={(on) => onChange(numeric ? (on ? "1" : "0") : on ? "On" : "Off")}
        />
      );
    }
    case "size":
      return (
        <SizeField
          value={value ?? fallback ?? ""}
          onChange={onChange}
          allowUnlimited={info.key === "memory_limit"}
          invalid={invalid}
        />
      );
    case "seconds":
    case "number":
      return (
        <>
          <input
            className="textbox w-28 text-end"
            inputMode="numeric"
            value={v}
            placeholder={fallback}
            aria-invalid={invalid}
            onChange={(e) => onChange(e.target.value.trim())}
          />
          {info.unit && <span className="w-6 text-body text-fg-2">{info.unit}</span>}
        </>
      );
    case "choice":
      return (
        <select
          className="textbox w-56"
          value={value ?? ""}
          onChange={(e) => onChange(e.target.value)}
        >
          {value === undefined && <option value="">{t("php.profile.notSetOption")}</option>}
          {known.choices.map((c) => (
            <option key={c} value={c}>
              {info.choiceLabels?.[c] ?? c}
            </option>
          ))}
        </select>
      );
    case "text": {
      const list = `dl-${info.key}`;
      const options =
        info.key === "date.timezone"
          ? timeZones().map((z) => ({ value: z, label: z }))
          : (info.presets ?? []);
      return (
        <>
          <input
            className="textbox w-72"
            list={options.length ? list : undefined}
            value={v}
            placeholder={fallback ?? t("php.profile.notSetPlaceholder")}
            aria-invalid={invalid}
            onChange={(e) => onChange(e.target.value)}
          />
          {options.length > 0 && (
            <datalist id={list}>
              {options.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </datalist>
          )}
        </>
      );
    }
  }
}

function overrideNotes(view: ProfileView, key: string) {
  const out: { build: string; value: string }[] = [];
  for (const o of view.overrides)
    for (const d of o.items)
      if (d.kind === "override-setting" && d.key === key) out.push({ build: o.build, value: d.value });
  return out;
}

function issueNotes(issues: Issue[], key: string) {
  return issues
    .filter((i) => i.key === key)
    .map((i) => ({ text: issueText(i), tone: i.level === "error" ? ("error" as const) : ("warning" as const) }));
}

// ----------------------------------------------------------------- page

export function ProfilePage() {
  const t = useT();
  const q = useQuery({ queryKey: ["profile"], queryFn: getProfile });
  const view = q.data;
  const baseText = view ? JSON.stringify(view.draft) : "";
  const [draft, setDraftState] = useState<Draft | null>(null);
  const [save, setSave] = useState(false);
  const [applyAll, setApplyAll] = useState<ApplyAllRequest>(null);
  const [addExt, setAddExt] = useState(false);
  const [migrate, setMigrate] = useState(false);
  const [iniReq, setIniReq] = useState<IniRequest>(null);
  const [newKey, setNewKey] = useState("");
  const [newValue, setNewValue] = useState("");
  const [newComment, setNewComment] = useState("");

  // A new profile from the app (after saving, or changed elsewhere): start
  // again from it, unless the page has its own changes on the same base.
  useEffect(() => {
    if (!view) return;
    if (keptDraft && keptDraft.base === baseText) setDraftState(keptDraft.draft);
    else {
      keptDraft = null;
      setDraftState(view.draft);
    }
  }, [baseText, view]);

  const setDraft = (d: Draft) => {
    setDraftState(d);
    keptDraft = { base: baseText, draft: d };
  };

  const issuesQ = useQuery({
    queryKey: ["profile-issues", draft],
    queryFn: () => checkProfileDraft(draft!),
    enabled: !!draft && !!view,
    placeholderData: (prev) => prev,
  });
  const issues = issuesQ.data ?? view?.issues ?? [];
  const errors = issues.filter((i) => i.level === "error");

  const migration = useQuery({ queryKey: ["migration"], queryFn: planMigration, retry: false });
  const toMigrate = migration.data?.filter((m) => m.change) ?? [];

  const known = useMemo(() => new Map(view?.known.map((k) => [k.key, k]) ?? []), [view]);

  if (q.isPending || !draft)
    return (
      <>
        <PageHeader />
        {q.isError ? (
          <InfoBar status="error" title={t("php.profile.readFailed")} detail={String(q.error)} />
        ) : (
          <LoadingState cards={5} />
        )}
      </>
    );
  if (!view) return null;

  const dirty = !same(view.draft, draft);
  const changes = changeCount(view.draft, draft);
  const set = (key: string, value: string | null) => {
    const s = { ...draft.settings };
    if (value === null) delete s[key];
    else s[key] = value;
    setDraft({ ...draft, settings: s });
  };
  const others = Object.keys(draft.settings).filter((k) => !KNOWN_KEYS.has(k));
  const builds = view.builds;
  const availability = new Map(view.available.map((a) => [a.name, a]));
  const pecl = new Set(view.pecl.map((p) => p.name.toLowerCase()));
  const zend = new Map(view.zend.map((z) => [z.name.toLowerCase(), z]));
  const extColumns: Column<string>[] = [
    {
      key: "name",
      header: t("php.extensions.extension"),
      rowHeader: true,
      cell: (e) => {
        const z = zend.get(e);
        return (
          <>
            {e}
            {view.extension_name_by_version[e] && (
              <span className="ms-2 text-caption text-fg-3">
                {Object.entries(view.extension_name_by_version[e])
                  .map(([rule, file]) => t("php.profile.fileIn", { file, rule }))
                  .join(", ")}
              </span>
            )}
            {pecl.has(e) && <span className="ms-2 text-caption text-fg-3">PECL</span>}
            {z && (
              <span className="ms-2 text-caption text-fg-3">
                Zend{z.builtInFrom ? ` · ${t("php.profile.builtInFrom", { version: z.builtInFrom })}` : ""}
              </span>
            )}
            {!view.draft.extensions.includes(e) && (
              <span className="ms-2 text-caption text-accent-fg">{t("php.profile.newTag")}</span>
            )}
          </>
        );
      },
    },
    ...builds.map(
      (b): Column<string> => ({
        key: b.name,
        header: <span title={b.name}>{shortVersion(b.version)}</span>,
        align: "center",
        cell: (e) =>
          pecl.has(e) || !!availability.get(e)?.builds.includes(b.name) ? (
            <FluentIcon glyph={G.check} size={12} className="text-fg-2" />
          ) : (
            <span className="text-fg-3" title={t("php.profile.noDll")} aria-label={t("php.profile.noDll")}>
              —
            </span>
          ),
      }),
    ),
    {
      key: "remove",
      header: <span className="sr-only">{t("php.profile.remove")}</span>,
      align: "end",
      cell: (e) => (
        <Button variant="subtle" onClick={() => setDraft({ ...draft, extensions: draft.extensions.filter((x) => x !== e) })}>
          {t("php.profile.remove")}
        </Button>
      ),
    },
  ];

  return (
    <>
      <PageHeader
        subtitle={
          <Trans
            text={t("php.profile.subtitle", { path: view.path })}
            components={{ code: <span className="selectable text-mono" /> }}
          />
        }
      />
      <div className="flex flex-col gap-1">
        {toMigrate.length > 0 && (
          <div className="mt-3">
            <InfoBar
              status="info"
              title={t("php.profile.migrate", { count: toMigrate.length })}
              action={<Button onClick={() => setMigrate(true)}>{t("php.profile.migrateAction")}</Button>}
            >
              {t("php.profile.migrateText")}
            </InfoBar>
          </div>
        )}

        {settingGroups().map((g) => (
          <SettingsGroup key={g.title} title={g.title}>
            <div className="rounded-control border border-card-stroke bg-card">
              {g.items.map((info) => {
                const k = known.get(info.key);
                if (!k) return null;
                const value = draft.settings[info.key];
                const saved = view.draft.settings[info.key];
                const fallback = view.defaults[info.key];
                const notes = [
                  ...issueNotes(issues, info.key),
                  ...overrideNotes(view, info.key).map((o) => ({
                    text: t(value !== saved ? "php.profile.overrideReplaced" : "php.profile.overrideKept", {
                      build: buildLabel(o.build),
                      value: o.value,
                    }),
                    tone: value !== saved ? ("warning" as const) : undefined,
                  })),
                ];
                if (value === undefined)
                  notes.unshift({
                    text:
                      fallback !== undefined && fallback !== ""
                        ? t("php.profile.notSetDefault", { value: fallback })
                        : t("php.profile.notSet"),
                    tone: undefined,
                  });
                return (
                  <Row
                    key={info.key}
                    title={info.label}
                    keyName={info.key}
                    description={info.help}
                    notes={notes}
                  >
                    <KnownField
                      info={info}
                      known={k}
                      value={value}
                      fallback={fallback}
                      invalid={issues.some((i) => i.key === info.key && i.level === "error")}
                      onChange={(v) => set(info.key, v)}
                    />
                    {value !== undefined && (
                      <Button
                        variant="subtle"
                        size="icon"
                        title={t("php.profile.useDefault")}
                        aria-label={t("php.profile.removeKey", { key: info.key })}
                        onClick={() => set(info.key, null)}
                      >
                        <FluentIcon glyph={G.undo} size={14} />
                      </Button>
                    )}
                  </Row>
                );
              })}
            </div>
          </SettingsGroup>
        ))}

        <SettingsGroup title={t("php.profile.otherSettings")}>
          <div className="rounded-control border border-card-stroke bg-card">
            {others.map((k) => (
              <Row key={k} title={k} notes={issueNotes(issues, k)}>
                <input
                  className="textbox w-72"
                  value={draft.settings[k]}
                  aria-invalid={issues.some((i) => i.key === k && i.level === "error")}
                  onChange={(e) => set(k, e.target.value)}
                />
                <Button
                  variant="subtle"
                  size="icon"
                  aria-label={t("php.profile.removeItem", { key: k })}
                  onClick={() => set(k, null)}
                >
                  <FluentIcon glyph={G.delete} size={14} />
                </Button>
              </Row>
            ))}
            <div className="flex items-center gap-2 border-t border-divider px-4 py-2.5 first:border-t-0">
              <input
                className="textbox w-64"
                placeholder={t("php.profile.keyPlaceholder")}
                value={newKey}
                onChange={(e) => setNewKey(e.target.value)}
              />
              <input
                className="textbox min-w-0 flex-1"
                placeholder={t("php.profile.valuePlaceholder")}
                value={newValue}
                onChange={(e) => setNewValue(e.target.value)}
              />
              <Button
                disabled={!newKey.trim() || newKey.trim() in draft.settings}
                onClick={() => {
                  set(newKey.trim(), newValue);
                  setNewKey("");
                  setNewValue("");
                }}
              >
                <FluentIcon glyph={G.add} size={14} />
                {t("php.profile.add")}
              </Button>
            </div>
          </div>
        </SettingsGroup>

        <SettingsGroup title={t("php.profile.extensions")}>
          <DataTable
            caption={t("php.profile.extensionsCaption")}
            columns={extColumns}
            rows={draft.extensions}
            rowKey={(e) => e}
          />
          <div className="rounded-control border border-card-stroke bg-card px-4 py-2">
            <div className="flex items-center justify-between gap-4">
              <span className="text-caption text-fg-2">{t("php.profile.extensionsNote")}</span>
              <Button onClick={() => setAddExt(true)}>
                <FluentIcon glyph={G.add} size={14} />
                {t("php.profile.addExtension")}
              </Button>
            </div>
          </div>
        </SettingsGroup>

        <SettingsGroup title={t("php.profile.paths")}>
          <div className="rounded-control border border-card-stroke bg-card px-4 py-2">
            {Object.entries(view.paths).map(([k, v]) => (
              <div key={k} className="flex gap-4 py-1 text-body">
                <span className="w-48 shrink-0 text-mono">{k}</span>
                <span className="selectable min-w-0 truncate text-mono text-fg-2">{v}</span>
              </div>
            ))}
            <p className="pt-1 text-caption text-fg-3">
              {t("php.profile.pathsNote")}
            </p>
          </div>
        </SettingsGroup>

        <SettingsGroup title={t("php.profile.commented")}>
          <div className="rounded-control border border-card-stroke bg-card">
            {draft.commentOut.map((k) => (
              <Row key={k} title={k} notes={issueNotes(issues, k)}>
                <Button
                  variant="subtle"
                  size="icon"
                  aria-label={t("php.profile.removeItem", { key: k })}
                  onClick={() => setDraft({ ...draft, commentOut: draft.commentOut.filter((x) => x !== k) })}
                >
                  <FluentIcon glyph={G.delete} size={14} />
                </Button>
              </Row>
            ))}
            <div className="flex items-center gap-2 border-t border-divider px-4 py-2.5 first:border-t-0">
              <input
                className="textbox w-64"
                placeholder={t("php.profile.commentPlaceholder")}
                value={newComment}
                onChange={(e) => setNewComment(e.target.value)}
              />
              <Button
                disabled={!newComment.trim() || draft.commentOut.includes(newComment.trim())}
                onClick={() => {
                  setDraft({ ...draft, commentOut: [...draft.commentOut, newComment.trim()] });
                  setNewComment("");
                }}
              >
                <FluentIcon glyph={G.add} size={14} />
                {t("php.profile.add")}
              </Button>
            </div>
          </div>
        </SettingsGroup>

        <SettingsGroup title={t("php.profile.overrides")}>
          <div className="rounded-control border border-card-stroke bg-card">
            {view.overrides.length === 0 && (
              <div className="px-4 py-3 text-body text-fg-2">{t("php.profile.noOverrides")}</div>
            )}
            {view.overrides.flatMap((o) =>
              o.items.map((d: Deviation) => {
                const item =
                  d.kind === "override-setting"
                    ? { kind: "setting" as const, name: d.key }
                    : d.kind === "override-extension"
                      ? { kind: "extension" as const, name: d.name }
                      : null;
                if (!item) return null;
                return (
                  <Row
                    key={`${o.build}:${item.kind}:${item.name}`}
                    title={`PHP ${o.version}`}
                    description={overrideText(d)}
                  >
                    <Button onClick={() => setIniReq({ name: o.build, action: { kind: "override-reset", item } })}>
                      {t("php.profile.backToProfile")}
                    </Button>
                    <Button onClick={() => setApplyAll({ kind: "promote", name: o.build, item })}>
                      {t("php.profile.useInAll")}
                    </Button>
                  </Row>
                );
              }),
            )}
          </div>
        </SettingsGroup>
      </div>

      <StickyBar
        actions={
          <>
            <Button disabled={!dirty} onClick={() => setDraft(view.draft)}>
              {t("php.profile.discard")}
            </Button>
            <Button disabled={!dirty || errors.length > 0} onClick={() => setSave(true)}>
              {t("php.profile.save")}
            </Button>
            <Button variant="accent" disabled={errors.length > 0} onClick={() => setApplyAll({ kind: "draft", draft })}>
              {t("php.profile.saveApply")}
            </Button>
          </>
        }
      >
        {dirty
          ? [
              t("php.profile.unsaved", { count: changes }),
              ...(errors.length ? [t("php.profile.toFix", { count: errors.length })] : []),
            ].join(" · ")
          : t("php.profile.saved")}
      </StickyBar>

      <SaveDialog draft={save ? draft : null} onClose={() => setSave(false)} />
      <ApplyAllDialog req={applyAll} onClose={() => setApplyAll(null)} />
      <MigrationDialog open={migrate} onClose={() => setMigrate(false)} />
      <AddExtensionDialog
        open={addExt}
        view={view}
        draft={draft}
        onAdd={(name) => setDraft({ ...draft, extensions: [...draft.extensions, name] })}
        onClose={() => setAddExt(false)}
      />
      <IniEditDialog req={iniReq} onClose={() => setIniReq(null)} />
    </>
  );
}
