import { useEffect, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  applyFix,
  type ComposerMigratePlan,
  type Fix,
  type FixPlan,
  type IntegratePlan,
  type LayoutPlan,
  type MigratePlan,
  type RepairPlan,
  type PathEdit,
  type SystemConflict,
  planFix,
} from "./api";
import { GIT_SYSTEM_SCRIPT, JAVA_SYSTEM_SCRIPT, NVM_SYSTEM_SCRIPT, SYSTEM_PATH_SCRIPT, YARN_SYSTEM_SCRIPT } from "./text";
import { buildLabel } from "../php/text";
import { baseName } from "../../lib/utils";
import { getT, Trans, type TextKey, useT } from "../../lib/i18n";
import { InfoBar } from "../../components/Settings";
import { DiffView } from "../../components/VersionDialogs";
import type { Hunk } from "../php/api";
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

const titles: Record<Fix, TextKey> = {
  "add-current-to-user-path": "doctor.dialog.title.addCurrentToUserPath",
  integrate: "doctor.dialog.title.integrate",
  "migrate-nvm": "doctor.dialog.title.migrateNvm",
  "migrate-layout": "doctor.dialog.title.migrateLayout",
  "migrate-composer": "doctor.dialog.title.migrateComposer",
  "repair-git": "doctor.dialog.title.repairGit",
  "repair-root": "doctor.dialog.title.repairRoot",
  "integrate-root-here": "doctor.dialog.title.integrateRootHere",
};

/** A path or a value inside a text of the catalog (<code>…</code>). */
const MONO = <span className="selectable text-mono" />;

/** The names of the system PATH conflicts that are not translated. */
const CONFLICT_NAMES = { php: "PHP", node: "Node/nvm", git: "Git", yarn: "Yarn", java: "Java" };

/** The elevated script of each conflict (the nvm one has its own text). */
const CONFLICT_SCRIPTS = {
  php: SYSTEM_PATH_SCRIPT,
  composer: SYSTEM_PATH_SCRIPT,
  git: GIT_SYSTEM_SCRIPT,
  yarn: YARN_SYSTEM_SCRIPT,
  java: JAVA_SYSTEM_SCRIPT,
};

/** The settings of Workbench for the Git (phase 18): the diff of
 * `etcgitgitconfig` and the `[include]` that connects the Git to it. */
function RepairGitView({ path, hunks, includeIn }: { path: string; hunks: Hunk[]; includeIn: string | null }) {
  const t = useT();
  return (
    <div className="flex flex-col gap-3 text-body">
      <p>
        <Trans text={t("doctor.dialog.repairGit.file", { path })} components={{ code: MONO }} />
      </p>
      <DiffView hunks={hunks} what={t("doctor.dialog.repairGit.theFile")} />
      {includeIn && (
        <p>
          <Trans text={t("doctor.dialog.repairGit.include", { dir: includeIn })} components={{ code: MONO }} />
        </p>
      )}
    </div>
  );
}

const FOLLOWUP: Record<string, TextKey> = {
  "junction-folder": "doctor.dialog.root.followup.junctionFolder",
  "junction-target": "doctor.dialog.root.followup.junctionTarget",
  "node-modules": "doctor.dialog.root.followup.nodeModules",
  "uv-tool": "doctor.dialog.root.followup.uvTool",
  "pnpm-globals": "doctor.dialog.root.followup.pnpmGlobals",
  "python-script": "doctor.dialog.root.followup.pythonScript",
  venvs: "doctor.dialog.root.followup.venvs",
  "other-pc": "doctor.dialog.root.followup.otherPc",
};

/** A moved or copied root (phase 23): what is written and what is left. */
function RootView({ plan }: { plan: RepairPlan }) {
  const t = useT();
  const list = (title: string, items: string[]) =>
    items.length > 0 && (
      <div>
        <p>{title}</p>
        <ul className="my-1 flex flex-col gap-0.5">
          {items.map((i) => (
            <li key={i} className="selectable text-mono">
              {i}
            </li>
          ))}
        </ul>
      </div>
    );
  return (
    <div className="flex flex-col gap-3 text-body">
      {plan.running.length > 0 && (
        <InfoBar status="warning" title={t("doctor.dialog.blocked")}>
          {t("doctor.dialog.root.running", { list: plan.running.join(", ") })}
        </InfoBar>
      )}
      {plan.from !== plan.to && <p>{t("doctor.dialog.root.from", { from: plan.from, to: plan.to })}</p>}
      {list(
        t("doctor.dialog.root.links"),
        plan.links.map((l) => `${l.link} → ${l.to}`),
      )}
      {plan.files.map((f) => (
        <div key={f.path}>
          <p className="selectable text-mono">{f.path}</p>
          <DiffView hunks={f.hunks} what={baseName(f.path)} />
        </div>
      ))}
      {list(t("doctor.dialog.root.pips"), plan.pips)}
      {list(
        t("doctor.dialog.userVars"),
        plan.vars.map((v) => `${v.name}: ${v.before.raw} → ${v.after.raw}`),
      )}
      {plan.run && <p>{t("doctor.dialog.root.autostart")}</p>}
      {plan.pep514Tags.length > 0 && <p>{t("doctor.dialog.root.pep514", { list: plan.pep514Tags.join(", ") })}</p>}
      {plan.profile && <p>{t("doctor.dialog.root.profile")}</p>}
      {plan.profile?.profiles.map((p) => (
        <DiffView key={p.host} hunks={p.hunks} what={p.path} />
      ))}
      {plan.followups.length > 0 && (
        <InfoBar status="warning" title={t("doctor.dialog.root.left")}>
          <ul className="flex flex-col gap-0.5">
            {plan.followups.map((f) => (
              <li key={f.code + f.subject} className="selectable">
                {FOLLOWUP[f.code] ? t(FOLLOWUP[f.code], { subject: f.subject }) : f.subject}
              </li>
            ))}
          </ul>
        </InfoBar>
      )}
    </div>
  );
}

/** The migration of the loose composer.phar (phase 18). */
function ComposerView({ plan }: { plan: ComposerMigratePlan }) {
  const t = useT();
  return (
    <div className="flex flex-col gap-2 text-body">
      <p>{t("doctor.dialog.composer.intro", { version: plan.version })}</p>
      <ul className="flex flex-col gap-0.5">
        <li>
          <Trans text={t("doctor.dialog.composer.sha", { sha: plan.sha256 })} components={{ code: MONO }} />
        </li>
        <li>
          <Trans text={t("doctor.dialog.composer.moves", { from: plan.phar, to: plan.dest })} components={{ code: MONO }} />
        </li>
        <li>{t("doctor.dialog.composer.launchers", { count: plan.launchers.length })}</li>
      </ul>
      <p className="text-caption text-fg-2">{t("doctor.dialog.composer.nothing")}</p>
    </div>
  );
}

/** The migration of data and tmp (phase 16): the renames, the variables,
 * the npmrc and the profile, with the diff of each php.ini. */
function LayoutView({ plan }: { plan: LayoutPlan }) {
  const t = useT();
  const a = plan.apply_all;
  return (
    <div className="flex flex-col gap-3 text-body">
      {plan.conflicts.length > 0 && (
        <InfoBar status="warning" title={t("doctor.dialog.blocked")}>
          {t("doctor.dialog.layout.conflicts", {
            list: plan.conflicts.map((c) => t("doctor.dialog.layout.both", { from: c.from, to: c.to })).join("; "),
          })}
        </InfoBar>
      )}
      {plan.moves.length > 0 && (
        <div>
          <p>{t("doctor.dialog.layout.moves")}</p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.moves.map((m) => (
              <li key={m.from} className="selectable text-mono">
                {m.from} → {m.to}
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.temp_files.length > 0 && (
        <p>{t("doctor.dialog.layout.temp", { count: plan.temp_files.length })}</p>
      )}
      {plan.vars.length > 0 && (
        <div>
          <p>{t("doctor.dialog.userVars")}</p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.vars.map((v) => (
              <li key={v.name}>
                <span className="text-mono">{v.name}</span>:{" "}
                <Trans text={t("doctor.dialog.becomes", { value: v.ours })} components={{ code: MONO }} />
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.npmrc.length > 0 && (
        <div>
          <p>{t("doctor.dialog.layout.npmrc")}</p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.npmrc.map((c) => (
              <li key={c.path} className="selectable text-mono">
                {c.path}
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.profile_kept.length > 0 && (
        <InfoBar status="info" title={t("doctor.dialog.layout.kept")}>
          {plan.profile_kept
            .map((k) => t("doctor.dialog.layout.keptItem", { key: k.key, value: k.value, default: k.new }))
            .join("; ")}
          .
        </InfoBar>
      )}
      {a && (
        <div className="flex flex-col gap-2">
          <p>{t("doctor.dialog.layout.profile")}</p>
          <DiffView hunks={a.save.hunks} what={t("doctor.dialog.layout.profileJson")} />
          {a.builds.map((b) => (
            <div key={b.build} className="flex flex-col gap-1">
              <p>{buildLabel(b.build)}:</p>
              <DiffView hunks={b.hunks} />
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function MigrateView({ plan, archive, script }: { plan: MigratePlan; archive: string; script: string }) {
  const t = useT();
  return (
    <div className="flex flex-col gap-3 text-body">
      {plan.blocked.length > 0 && (
        <InfoBar status="warning" title={t("doctor.dialog.blocked")}>
          {plan.blocked.join(" ")}
        </InfoBar>
      )}
      {plan.moves.length > 0 && (
        <div>
          <p>
            <Trans text={t("doctor.dialog.migrate.moves", { dir: archive })} components={{ code: MONO }} />
          </p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.moves.map((m) => (
              <li key={m.from} className="selectable text-mono">
                {m.from} → {m.to}
                {m.link ? `  (${t("doctor.dialog.migrate.link")})` : ""}
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.userVars.length > 0 && (
        <div>
          <p>{t("doctor.dialog.migrate.vars")}</p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.userVars.map(([n, v]) => (
              <li key={n} className="selectable text-mono">
                − {n} = {v.raw}
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.path.removed.length > 0 && (
        <div>
          <p>{t("doctor.dialog.migrate.path")}</p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.path.removed.map((e) => (
              <li key={e} className="selectable text-mono">
                − {e}
              </li>
            ))}
          </ul>
        </div>
      )}
      {plan.pnpmKept && (
        <p className="text-caption text-fg-2">
          {t("doctor.dialog.migrate.pnpmKept", { path: plan.pnpmKept })}
        </p>
      )}
      {plan.systemLeft.length > 0 && (
        <p className="text-caption text-fg-2">
          {t("doctor.dialog.migrate.system", { list: plan.systemLeft.join("; "), script })}
        </p>
      )}
    </div>
  );
}

function keyText(p: PathEdit, exists = true) {
  const t = getT();
  const key = `${p.key.hive}\\${p.key.subkey}`;
  return exists
    ? t("doctor.dialog.path.keyKept", { key, kind: p.current.kind })
    : t("doctor.dialog.path.keyNew", { key });
}

function PathPlan({ edit, exists }: { edit: PathEdit; exists?: boolean }) {
  const t = useT();
  if (edit.added.length === 0 && edit.replaced.length === 0)
    return <p className="text-body">{t("doctor.dialog.path.done")}</p>;
  return (
    <div className="text-body">
      <p>{t("doctor.dialog.path.added")}</p>
      <ul className="my-1 flex flex-col gap-0.5">
        {edit.added.map((e) => (
          <li key={e} className="selectable text-mono">
            + {e}
          </li>
        ))}
        {edit.replaced.map(([o, n]) => (
          <li key={o} className="selectable text-mono">
            {o} → {n} ({t("doctor.dialog.path.inPlace")})
          </li>
        ))}
      </ul>
      <p className="text-caption text-fg-2">{keyText(edit, exists)}</p>
    </div>
  );
}

function IntegrateExtra({
  plan,
  composerHome,
  currentLink,
  version,
  setVersion,
  replace,
  setReplace,
}: {
  plan: IntegratePlan;
  composerHome: string;
  currentLink: string;
  version: string | null;
  setVersion: (v: string) => void;
  replace: boolean;
  setReplace: (v: boolean) => void;
}) {
  const ch = plan.composer_home;
  const j = plan.junction;
  const otherVars = plan.vars.filter((v) => v.state === "other");
  const toolJunctions = [
    ["bin\\node\\current", plan.node_junction],
    ["bin\\pnpm\\current", plan.pnpm_junction],
    ["bin\\yarn\\current", plan.yarn_junction],
    ["bin\\bun\\current", plan.bun_junction],
    ["bin\\deno\\current", plan.deno_junction],
    ["bin\\python\\current", plan.python_junction],
    ["bin\\uv\\current", plan.uv_junction],
    ["bin\\composer\\current", plan.composer_junction],
    ["bin\\git\\current", plan.git_junction],
    ["bin\\java\\current", plan.java_junction],
    ["bin\\sqlite\\current", plan.sqlite_junction],
    ["bin\\mysql\\current", plan.mysql_junction],
    ["bin\\mailpit\\current", plan.mailpit_junction],
    ["bin\\nginx\\current", plan.nginx_junction],
    ["bin\\postgresql\\current", plan.postgres_junction],
  ] as const;
  const t = useT();
  const conflict = (k: SystemConflict["kind"]) =>
    k === "composer" ? t("doctor.dialog.integrate.oldComposer") : CONFLICT_NAMES[k];
  // One script per kind of conflict, as the tray dialog does.
  const scripts = [
    ...new Set(
      plan.system_path.map((c) =>
        c.kind === "node"
          ? t("doctor.dialog.integrate.nvmScript", { script: NVM_SYSTEM_SCRIPT })
          : CONFLICT_SCRIPTS[c.kind],
      ),
    ),
  ];
  return (
    <>
      {plan.vars.length > 0 && (
        <div className="text-body">
          <p>{t("doctor.dialog.userVars")}</p>
          <ul className="my-1 flex flex-col gap-0.5">
            {plan.vars.map((v) => (
              <li key={v.name}>
                <span className="text-mono">{v.name}</span>:{" "}
                {v.state === "missing" && (
                  <Trans text={t("doctor.dialog.becomes", { value: v.ours })} components={{ code: MONO }} />
                )}
                {v.state === "ours" && t("doctor.dialog.integrate.varOk")}
                {v.state === "obsolete" && (
                  <Trans
                    text={t("doctor.dialog.integrate.varMoves", { from: v.value.raw, to: v.ours })}
                    components={{ code: MONO }}
                  />
                )}
                {v.state === "other" && (
                  <Trans text={t("doctor.dialog.integrate.varOther", { value: v.value.raw })} components={{ code: MONO }} />
                )}
              </li>
            ))}
          </ul>
          {otherVars.length > 0 && (ch.state !== "other" || !plan.composer) && (
            <label className="mt-2 flex items-center gap-2">
              <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} />
              {t("doctor.dialog.integrate.replaceVars", { list: otherVars.map((v) => v.name).join(", ") })}
            </label>
          )}
        </div>
      )}
      {toolJunctions.map(([link, tj]) =>
        tj.state === "create" ? (
          <p key={link} className="text-body">
            <Trans
              text={t("doctor.dialog.integrate.toolJunction", { link, version: tj.default })}
              components={{ code: <span className="text-mono" /> }}
            />
          </p>
        ) : null,
      )}
      {plan.yarn_launchers && (
        <p className="text-body">
          <Trans text={t("doctor.dialog.integrate.yarnLaunchers")} components={{ code: <span className="text-mono" /> }} />
        </p>
      )}
      <div className="text-body" hidden={!plan.composer}>
        <p>
          COMPOSER_HOME:{" "}
          {ch.state === "missing" && (
            <Trans text={t("doctor.dialog.integrate.homeBecomes", { value: composerHome })} components={{ code: MONO }} />
          )}
          {ch.state === "ours" && t("doctor.dialog.integrate.homeOk")}
          {ch.state === "other" && (
            <Trans text={t("doctor.dialog.integrate.homeOther", { value: ch.value.raw })} components={{ code: MONO }} />
          )}
        </p>
        {ch.state === "other" && (
          <label className="mt-2 flex items-center gap-2">
            <input type="checkbox" checked={replace} onChange={(e) => setReplace(e.target.checked)} />
            <span>
              <Trans
                text={t("doctor.dialog.integrate.replaceHome", { value: composerHome })}
                components={{ code: <span className="text-mono" /> }}
              />
              {otherVars.length > 0 &&
                ` ${t("doctor.dialog.integrate.alsoVars", { list: otherVars.map((v) => v.name).join(", ") })}`}
            </span>
          </label>
        )}
      </div>
      <div className="text-body">
        <p>
          <Trans
            text={t("doctor.dialog.integrate.junction", { link: currentLink })}
            components={{ code: <span className="text-mono" /> }}
          />{" "}
          {j.state === "present" && t("doctor.dialog.integrate.junctionPresent", { version: buildLabel(baseName(j.target)) })}
          {j.state === "create" && t("doctor.dialog.integrate.junctionCreate")}
          {j.state === "no-builds" && t("doctor.dialog.integrate.junctionNoBuilds")}
          {j.state === "broken" && t("doctor.dialog.integrate.junctionBroken")}
        </p>
        {j.state === "create" && (
          <div className="mt-1 flex flex-col gap-1" role="radiogroup">
            {j.candidates.map((c) => (
              <label key={c} className="flex items-center gap-2">
                <input
                  type="radio"
                  name="version"
                  checked={(version ?? j.default) === c}
                  onChange={() => setVersion(c)}
                />
                {buildLabel(c)} <span className="text-caption text-fg-3">{c}</span>
              </label>
            ))}
          </div>
        )}
      </div>
      {plan.system_path.length > 0 && (
        <InfoBar status="warning" title={t("doctor.dialog.integrate.systemTitle")}>
          {t("doctor.dialog.integrate.system", {
            list: plan.system_path.map((c) => `${c.entry} (${conflict(c.kind)})`).join("; "),
            script: scripts.join(", "),
          })}
        </InfoBar>
      )}
    </>
  );
}

function PlanView({
  p,
  version,
  setVersion,
  replace,
  setReplace,
}: {
  p: FixPlan;
  version: string | null;
  setVersion: (v: string) => void;
  replace: boolean;
  setReplace: (v: boolean) => void;
}) {
  const t = useT();
  if (p.noop) return <p className="text-body">{t("doctor.dialog.noop")}</p>;
  return (
    <>
      {p.fix === "add-current-to-user-path" ? (
        <PathPlan edit={p.plan} />
      ) : p.fix === "migrate-nvm" ? (
        <MigrateView plan={p.plan} archive={p.archive_dir} script={p.system_script} />
      ) : p.fix === "migrate-layout" ? (
        <LayoutView plan={p.plan} />
      ) : p.fix === "migrate-composer" ? (
        p.plan && <ComposerView plan={p.plan} />
      ) : p.fix === "repair-root" ? (
        <RootView plan={p.plan} />
      ) : p.fix === "repair-git" ? (
        <RepairGitView path={p.path} hunks={p.hunks} includeIn={p.include_in} />
      ) : (
        <>
          <PathPlan edit={p.plan.path} exists={p.plan.path_exists} />
          <IntegrateExtra
            plan={p.plan}
            composerHome={p.composer_home}
            currentLink={p.current_link}
            version={version}
            setVersion={setVersion}
            replace={replace}
            setReplace={setReplace}
          />
        </>
      )}
      <p className="text-caption text-fg-2">
        <Trans text={t("doctor.dialog.backupBefore", { dir: p.backup_dir })} components={{ code: MONO }} />
      </p>
    </>
  );
}

/** ContentDialog of a doctor fix: shows the core plan, applies it with a
 * backup. Cancelar is the default button. */
export function FixDialog({ fix, onClose }: { fix: Fix | null; onClose: () => void }) {
  const t = useT();
  const qc = useQueryClient();
  const [version, setVersion] = useState<string | null>(null);
  const [replace, setReplace] = useState(false);
  const cancelRef = useRef<HTMLButtonElement>(null);

  const plan = useQuery({
    queryKey: ["fix-plan", fix],
    queryFn: () => planFix(fix!),
    enabled: fix !== null,
    gcTime: 0,
    staleTime: Infinity,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: () => applyFix(fix!, version, replace),
    onSettled: () => {
      qc.invalidateQueries({ queryKey: ["doctor"] });
      qc.invalidateQueries({ queryKey: ["state"] });
    },
  });

  useEffect(() => {
    if (fix === null) {
      setVersion(null);
      setReplace(false);
      apply.reset();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fix]);

  const done = apply.isSuccess;
  return (
    <Dialog open={fix !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          cancelRef.current?.focus();
        }}
      >
        <DialogBody>
          <DialogTitle>{fix ? t(titles[fix]) : ""}</DialogTitle>
          <DialogDescription className="text-fg-2">
            {done ? t("doctor.dialog.ready") : t("doctor.dialog.description")}
          </DialogDescription>
          {plan.isPending && <p className="text-body text-fg-2">{t("doctor.dialog.planning")}</p>}
          {plan.isError && (
            <InfoBar status="error" title={t("doctor.dialog.planFailed")} detail={String(plan.error)} />
          )}
          {plan.data && !done && (
            <PlanView
              p={plan.data}
              version={version}
              setVersion={setVersion}
              replace={replace}
              setReplace={setReplace}
            />
          )}
          {apply.isError && (
            <InfoBar status="error" title={t("doctor.dialog.failed")} detail={String(apply.error)} />
          )}
          {done && (
            <InfoBar status="ok" title={t("doctor.dialog.applied")}>
              {apply.data.backup ? (
                <Trans text={t("doctor.dialog.backupDone", { dir: apply.data.backup })} components={{ code: MONO }} />
              ) : (
                t("doctor.dialog.nothingWritten")
              )}
            </InfoBar>
          )}
        </DialogBody>
        <DialogFooter>
          {!done && (
            <Button
              variant="accent"
              disabled={
                !plan.data ||
                plan.data.noop ||
                apply.isPending ||
                apply.isError ||
                (plan.data.fix === "migrate-nvm" && plan.data.plan.blocked.length > 0) ||
                (plan.data.fix === "repair-root" && plan.data.plan.running.length > 0) ||
                (plan.data.fix === "migrate-layout" && plan.data.plan.conflicts.length > 0)
              }
              onClick={() => apply.mutate()}
            >
              {apply.isPending ? t("common.actions.applying") : t("doctor.dialog.apply")}
            </Button>
          )}
          <DialogClose asChild>
            <Button ref={cancelRef}>{done ? t("common.actions.close") : t("common.actions.cancel")}</Button>
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
