// The texts of the doctor checks and findings. The core speaks English
// (codes, messages for the CLI); the UI composes its own text from the
// code, the subject and the structured deviation, through the catalog.
import type { AdminRequest, Check, CheckStatus, Finding, Fix } from "./api";
import { buildLabel, deviationText } from "../php/text";
import { getT, type TextKey } from "../../lib/i18n";

export const SYSTEM_PATH_SCRIPT = "wb admin run system-path-php --apply";
/** The elevated script that takes nvm-windows out of the system environment. */
export const NVM_SYSTEM_SCRIPT = "wb admin run nvm-system --apply";
/** The elevated script that takes the Git of the system out of the system PATH. */
export const GIT_SYSTEM_SCRIPT = "wb admin run git-system --apply";
export const YARN_SYSTEM_SCRIPT = "wb admin run yarn-system --apply";
export const JAVA_SYSTEM_SCRIPT = "wb admin run java-system --apply";

const CHECK_TITLE: Record<Check, TextKey> = {
  builds: "doctor.check.builds",
  junction: "doctor.check.junction",
  "system-path": "doctor.check.systemPath",
  conflicts: "doctor.check.conflicts",
  "user-path": "doctor.check.userPath",
  "composer-home": "doctor.check.composerHome",
  composer: "doctor.check.composer",
  git: "doctor.check.git",
  "vc-runtime": "doctor.check.vcRuntime",
  profile: "doctor.check.profile",
  node: "doctor.check.node",
  python: "doctor.check.python",
  java: "doctor.check.java",
  sqlite: "doctor.check.sqlite",
  services: "doctor.check.services",
  web: "doctor.check.web",
};

export function checkTitle(c: Check): string {
  return getT()(CHECK_TITLE[c]);
}

/** One line under the check title. */
export function checkSummary(c: CheckStatus): string {
  const t = getT();
  const real = c.findings.filter((f) => f.severity !== "info");
  if (c.state !== "ok") {
    const e = real.filter((f) => f.severity === "error").length;
    const w = real.filter((f) => f.severity === "warning").length;
    const parts = [];
    if (e) parts.push(t("doctor.summary.errors", { count: e }));
    if (w) parts.push(t("doctor.summary.warnings", { count: w }));
    return parts.join(" · ");
  }
  const n = Number(c.detail ?? 0);
  const allGood = t("doctor.summary.allGood");
  switch (c.check) {
    case "builds":
      return t("doctor.summary.builds", { count: n });
    case "junction":
      return c.detail ? t("doctor.summary.junction", { version: c.detail }) : allGood;
    case "system-path":
      return t("doctor.summary.systemPath");
    case "conflicts":
      return t("doctor.summary.conflicts");
    case "user-path":
      return t("doctor.summary.userPath");
    case "composer-home":
      return c.detail ?? allGood;
    case "composer":
      return c.detail ? t("doctor.summary.composer", { version: c.detail }) : t("doctor.summary.noComposer");
    case "git":
      return c.detail ? t("doctor.summary.git", { version: c.detail }) : t("doctor.summary.noGit");
    case "vc-runtime":
      return c.detail ? t("doctor.summary.vcVersion", { version: c.detail }) : t("doctor.summary.vcInstalled");
    case "profile":
      return t("doctor.summary.profile", { count: n });
    case "node":
      return c.detail ? t("doctor.summary.node", { version: c.detail }) : t("doctor.summary.noNode");
    case "python":
      return c.detail ? t("doctor.summary.python", { version: c.detail }) : t("doctor.summary.noPython");
    case "java":
      return c.detail ? t("doctor.summary.java", { version: c.detail }) : t("doctor.summary.noJava");
    case "sqlite":
      return c.detail ? t("doctor.summary.sqlite", { version: c.detail }) : t("doctor.summary.noSqlite");
    case "services":
      return c.detail ?? t("doctor.summary.noServices");
    case "web":
      return c.detail ?? allGood;
  }
}

/** Codes whose subject is a build folder name (shown as "PHP x.y" in the text). */
const BUILD_SUBJECT = new Set([
  "no-version-resource",
  "version-mismatch",
  "vcredist-old",
  "profile-check-failed",
  "profile-deviation",
  "ini-extra-extension",
  "override-setting",
  "override-extension",
  "override-invalid",
  "php-sqlite-off",
  "php-sqlite-dll-missing",
]);

export const SERVICE_SCRIPT = "wb admin run windows-service";

/** The script that takes care of a finding, as typed in PowerShell (a
 *  simulation: it applies only with -Apply). */
export function findingCommand(f: Finding): string | undefined {
  const script: Record<string, string> = {
    "system-path-php": SYSTEM_PATH_SCRIPT,
    "system-path-composer": SYSTEM_PATH_SCRIPT,
    "system-path-node": NVM_SYSTEM_SCRIPT,
    "system-path-nvm-vars": NVM_SYSTEM_SCRIPT,
    "system-path-git": GIT_SYSTEM_SCRIPT,
    "system-path-yarn": YARN_SYSTEM_SCRIPT,
    "system-path-java": JAVA_SYSTEM_SCRIPT,
  };
  if (f.code === "conflict-windows-service" && f.severity !== "info" && f.subject) {
    const name = /^[\w.-]+$/.test(f.subject) ? f.subject : `'${f.subject.replace(/'/g, "''")}'`;
    return `${SERVICE_SCRIPT} --service ${name} --apply`;
  }
  return script[f.code];
}

/** What the "Resolve" button of a finding asks the app to run as administrator. */
export function findingAction(f: Finding): AdminRequest | undefined {
  if ((f.code === "system-path-php" || f.code === "system-path-composer") && f.subject) {
    // Only what was found.
    return { action: "system-path-php", options: { entries: [f.subject] } };
  }
  if (f.code === "postgres-windows-service-auto" && f.subject) {
    return { action: "pg-service", options: { service: f.subject } };
  }
  const action: Record<string, string> = {
    "system-path-node": "nvm-system",
    "system-path-nvm-vars": "nvm-system",
    "system-path-git": "git-system",
    "system-path-yarn": "yarn-system",
    "system-path-java": "java-system",
    "java-system-home": "java-system",
    "git-ssh-agent-off": "ssh-agent",
    "hosts-block-missing": "hosts",
    "hosts-names-missing": "hosts",
    "dns-nrpt-missing": "dns-rule",
    "dns-nrpt-other-server": "dns-rule",
    "vcredist-missing": "vcredist",
    "vcredist-old": "vcredist",
  };
  if (f.code === "hosts-writable") return { action: "hosts", options: { restore_acl: true } };
  if (f.code === "conflict-windows-service") {
    return f.severity !== "info" && f.subject && /^[\w.$-]+$/.test(f.subject)
      ? { action: "windows-service", options: { service: f.subject } }
      : undefined;
  }
  return action[f.code] ? { action: action[f.code] } : undefined;
}

export type FindingText = {
  title: string;
  /** Extra explanation or what to do by hand. */
  hint?: string;
  /** A path or entry, shown in mono under the title. */
  subject?: string;
};

export function findingText(f: Finding): FindingText {
  const s = f.subject ?? "";
  const b = BUILD_SUBJECT.has(f.code) ? buildLabel(s) : s;
  const t = getT();
  const elevated = t("doctor.finding.elevated", { script: SYSTEM_PATH_SCRIPT });
  const choose = t("doctor.finding.choose");
  const r = (title: string, hint?: string, subject?: string): FindingText => ({
    title,
    hint,
    subject,
  });
  switch (f.code) {
    case "discovery-failed":
      return r(t("doctor.finding.discoveryFailed.title"), f.message);
    case "no-builds":
      return r(t("doctor.finding.noBuilds.title"), undefined, s);
    case "no-version-resource":
      return r(t("doctor.finding.noVersionResource.title", { subject: b }));
    case "version-mismatch":
      return r(t("doctor.finding.versionMismatch.title", { subject: b }), f.message);
    case "ignored-folder":
      return r(t("doctor.finding.ignoredFolder.title", { subject: s }), f.message);
    case "junction-unreadable":
      return r(t("doctor.finding.junctionUnreadable.title"), f.message);
    case "junction-missing":
      return r(t("doctor.finding.junctionMissing.title"), choose);
    case "not-junction":
      return r(
        t("doctor.finding.notJunction.title"),
        t("doctor.finding.notJunction.hint", { choose }),
      );
    case "junction-dangling":
      return r(t("doctor.finding.junctionDangling.title"), choose, s);
    case "junction-not-nts":
      return r(t("doctor.finding.junctionNotNts.title"), choose, s);
    case "junction-unknown-target":
      return r(t("doctor.finding.junctionUnknownTarget.title"), choose, s);
    case "junction-leftover":
      return r(
        t("doctor.finding.junctionLeftover.title"),
        t("doctor.finding.junctionLeftover.hint"),
        s,
      );
    case "system-path-unreadable":
      return r(t("doctor.finding.systemPathUnreadable.title"), f.message);
    case "system-path-php":
      return r(
        t("doctor.finding.systemPathPhp.title"),
        t("doctor.finding.systemPathPhp.hint", { elevated }),
        s,
      );
    case "system-path-composer":
      return r(t("doctor.finding.systemPathComposer.title"), elevated, s);
    case "user-path-unreadable":
      return r(t("doctor.finding.userPathUnreadable.title"), f.message);
    case "user-path-missing-current":
      return r(
        t("doctor.finding.userPathMissingCurrent.title"),
        t("doctor.finding.userPathMissingCurrent.hint"),
        s,
      );
    case "user-path-shadowed":
      return r(
        t("doctor.finding.userPathShadowed.title"),
        t("doctor.finding.userPathShadowed.hint"),
        s,
      );
    case "wb-missing":
      return r(t("doctor.finding.wbMissing.title"), t("doctor.finding.wbMissing.hint"), s);
    case "user-path-missing-composer":
      return r(t("doctor.finding.userPathMissingComposer.title"), t("doctor.finding.userPathMissingComposer.hint"), s);
    case "user-path-missing-composer-vendor":
      return r(
        t("doctor.finding.userPathMissingComposerVendor.title"),
        t("doctor.finding.userPathMissingComposerVendor.hint"),
        s,
      );
    case "user-path-missing-wb":
      return r(t("doctor.finding.userPathMissingWb.title"), t("doctor.finding.userPathMissingWb.hint"), s);
    case "root-moved":
      return r(t("doctor.finding.rootMoved.title"), t("doctor.finding.rootMoved.hint"), s);
    case "root-copied":
      return r(t("doctor.finding.rootCopied.title"), t("doctor.finding.rootCopied.hint"), s);
    case "root-not-integrated":
      return r(t("doctor.finding.rootNotIntegrated.title"), t("doctor.finding.rootNotIntegrated.hint", { root: s }));
    case "root-other-pc":
      return r(t("doctor.finding.rootOtherPc.title"), t("doctor.finding.rootOtherPc.hint"));
    case "layout-old":
      return r(
        t("doctor.finding.layoutOld.title"),
        f.fixes?.length
          ? t("doctor.finding.layoutOld.hint")
          : f.hint,
        s,
      );
    case "composer-home-unreadable":
      return r(t("doctor.finding.composerHomeUnreadable.title"), f.message);
    case "composer-home-missing":
      return r(t("doctor.finding.composerHomeMissing.title"), t("doctor.finding.composerHomeMissing.hint"), s);
    case "composer-home-other":
      return r(t("doctor.finding.composerHomeOther.title"), undefined, s);

    case "composer-unmanaged":
      return r(t("doctor.finding.composerUnmanaged.title"), t("doctor.finding.composerUnmanaged.hint"), s);
    case "composer-current-missing":
      return r(t("doctor.finding.composerCurrentMissing.title"), undefined, s);
    case "composer-current-broken":
      return r(t("doctor.finding.composerCurrentBroken.title"), t("doctor.finding.composerCurrentBroken.hint"), s);
    case "composer-launcher-other":
      return r(t("doctor.finding.composerLauncherOther.title"), t("doctor.finding.composerLauncherOther.hint"), s);
    case "composer-modified":
      return r(t("doctor.finding.composerModified.title", { subject: s }), t("doctor.finding.composerModified.hint"));
    case "vcredist-missing":
      return r(
        t("doctor.finding.vcredistMissing.title"),
        t("doctor.finding.vcredistMissing.hint"),
      );
    case "vcredist-old":
      return r(t("doctor.finding.vcredistOld.title", { subject: b }), f.message);
    case "profile-missing":
      return r(t("doctor.finding.profileMissing.title"), undefined, s);
    case "profile-invalid":
      return r(t("doctor.finding.profileInvalid.title"), f.message);
    case "profile-check-failed":
      return r(t("doctor.finding.profileCheckFailed.title", { subject: b }), f.message);
    case "profile-deviation":
    case "ini-extra-extension":
    case "override-setting":
    case "override-extension":
      return r(f.deviation ? `${b}: ${deviationText(f.deviation)}` : f.message);
    case "php-sqlite-off":
      return r(t("doctor.finding.phpSqliteOff.title", { subject: b }), t("doctor.finding.phpSqliteOff.hint"));
    case "php-sqlite-dll-missing":
      return r(t("doctor.finding.phpSqliteDllMissing.title", { subject: b }), f.message);
    case "sqlite-junction-missing":
      return r(t("doctor.finding.toolJunctionMissing.title", { tool: "sqlite" }), t("doctor.finding.toolJunctionMissing.hint", { tool: "SQLite" }), s);
    case "sqlite-junction-broken":
      return r(t("doctor.finding.toolJunctionBroken.title", { tool: "sqlite" }), t("doctor.finding.toolJunctionBroken.hint", { tool: "SQLite" }), s);
    case "sqlite-not-in-path":
      return r(t("doctor.finding.toolPathMissing.title", { tool: "SQLite" }), undefined, s);
    case "sqlite-system-shadowed":
      return r(t("doctor.finding.sqliteSystemShadowed.title"), t("doctor.finding.sqliteSystemShadowed.hint"), s);
    case "override-invalid":
      return r(t("doctor.finding.overrideInvalid.title", { subject: b }), f.message);
    case "system-path-node":
      return r(
        t("doctor.finding.systemPathNode.title"),
        t("doctor.finding.systemPathNode.hint", { script: NVM_SYSTEM_SCRIPT }),
        s,
      );
    case "system-path-git":
      return r(
        t("doctor.finding.systemPathGit.title"),
        t("doctor.finding.systemPathGit.hint", { script: GIT_SYSTEM_SCRIPT }),
        s,
      );
    case "system-path-java":
      return r(
        t("doctor.finding.systemPathJava.title"),
        t("doctor.finding.systemPathJava.hint", { script: JAVA_SYSTEM_SCRIPT }),
        s,
      );
    case "java-version-mismatch":
      return r(t("doctor.finding.nodeVersionMismatch.title", { subject: s }), f.message);
    case "java-ignored-folder":
      return r(t("doctor.finding.javaIgnoredFolder.title", { subject: s }), f.message);
    case "java-junction-missing":
      return r(t("doctor.finding.toolJunctionMissing.title", { tool: "java" }), t("doctor.finding.toolJunctionMissing.hint", { tool: "Java" }), s);
    case "java-junction-broken":
      return r(t("doctor.finding.toolJunctionBroken.title", { tool: "java" }), t("doctor.finding.toolJunctionBroken.hint", { tool: "Java" }), s);
    case "java-path-missing":
      return r(t("doctor.finding.toolPathMissing.title", { tool: "Java" }), undefined, s);
    case "java-home-missing":
      return r(t("doctor.finding.javaHomeMissing.title"), t("doctor.finding.javaHomeMissing.hint"));
    case "java-home-other":
      return r(t("doctor.finding.javaHomeOther.title"), t("doctor.finding.javaHomeOther.hint"), f.message);
    case "java-system-home":
      return r(
        t("doctor.finding.javaSystemHome.title"),
        t("doctor.finding.javaSystemHome.hint", { script: JAVA_SYSTEM_SCRIPT }),
        s,
      );
    case "java-options-set":
      return r(t("doctor.finding.javaOptionsSet.title", { subject: s }), t("doctor.finding.javaOptionsSet.hint"));
    case "java-gradle-daemon-stale":
      return r(t("doctor.finding.javaDaemonStale.title", { subject: s }), t("doctor.finding.javaDaemonStale.hint"));
    case "android-home-missing":
      return r(t("doctor.finding.androidHomeMissing.title", { subject: s }), t("doctor.finding.androidHomeMissing.hint"));
    case "android-home-invalid":
      return r(t("doctor.finding.androidHomeInvalid.title"), t("doctor.finding.androidHomeInvalid.hint"), s);
    case "android-sdk-root-differs":
      return r(t("doctor.finding.androidSdkRootDiffers.title"), t("doctor.finding.androidSdkRootDiffers.hint"), s);
    case "android-platform-tools-path":
      return r(t("doctor.finding.androidAdbPath.title"), t("doctor.finding.androidAdbPath.hint"), s);
    case "android-cmdline-tools-missing":
      return r(t("doctor.finding.androidCmdlineTools.title"), t("doctor.finding.androidCmdlineTools.hint"), s);
    case "system-path-yarn":
      return r(
        t("doctor.finding.systemPathYarn.title"),
        t("doctor.finding.systemPathYarn.hint", { script: YARN_SYSTEM_SCRIPT }),
        s,
      );
    case "user-path-missing-git":
      return r(t("doctor.finding.userPathMissingGit.title"), t("doctor.finding.userPathMissingGit.hint"), s);
    // The managed CLIs (phase 25); the subject is the id of the CLI.
    case "cli-path-missing":
      return r(t("doctor.finding.cliPathMissing.title", { subject: s }), t("doctor.finding.cliPathMissing.hint"));
    case "cli-current-missing":
      return r(t("doctor.finding.cliCurrentMissing.title", { subject: s }), t("doctor.finding.cliCurrentMissing.hint", { subject: s }));
    case "cli-modified":
      return r(t("doctor.finding.cliModified.title", { subject: s }), t("doctor.finding.cliModified.hint", { subject: s }));
    // The subject is the other copy (the program's full path).
    case "cli-shadowed":
      return r(t("doctor.finding.cliShadowed.title"), t("doctor.finding.cliShadowed.hint"), s);
    case "cli-other-copy":
      return r(t("doctor.finding.cliOtherCopy.title"), t("doctor.finding.cliOtherCopy.hint"), s);

    case "git-current-missing":
      return r(t("doctor.finding.gitCurrentMissing.title"), undefined, s);
    case "git-current-broken":
      return r(t("doctor.finding.gitCurrentBroken.title"), t("doctor.finding.gitCurrentBroken.hint"), s);
    case "git-system-config-missing":
      return r(t("doctor.finding.gitSystemConfigMissing.title"), t("doctor.finding.gitSystemConfigMissing.hint"), s);
    case "git-identity-missing":
      return r(t("doctor.finding.gitIdentityMissing.title"), t("doctor.finding.gitIdentityMissing.hint"));
    case "git-ssh-agent-off":
      return r(t("doctor.finding.gitSshAgentOff.title"), t("doctor.finding.gitSshAgentOff.hint"));
    case "git-update-available":
      return r(t("doctor.finding.gitUpdateAvailable.title", { version: s }), t("doctor.finding.gitUpdateAvailable.hint"));
    case "system-path-nvm-vars":
      return r(
        t("doctor.finding.systemPathNvmVars.title"),
        t("doctor.finding.systemPathNvmVars.hint", { script: NVM_SYSTEM_SCRIPT }),
        s,
      );
    case "node-version-mismatch":
    case "pnpm-version-mismatch":
      return r(t("doctor.finding.nodeVersionMismatch.title", { subject: s }), f.message);
    case "node-ignored-folder":
      return r(t("doctor.finding.nodeIgnoredFolder.title", { subject: s }), f.message);
    case "yarn-version-mismatch":
    case "bun-version-mismatch":
    case "deno-version-mismatch":
      return r(t("doctor.finding.nodeVersionMismatch.title", { subject: s }), f.message);
    case "yarn-ignored-folder":
      return r(t("doctor.finding.yarnIgnoredFolder.title", { subject: s }), f.message);
    case "bun-ignored-folder":
      return r(t("doctor.finding.bunIgnoredFolder.title", { subject: s }), f.message);
    case "deno-ignored-folder":
      return r(t("doctor.finding.denoIgnoredFolder.title", { subject: s }), f.message);
    case "yarn-junction-missing":
    case "bun-junction-missing":
    case "deno-junction-missing": {
      const tool = f.code.split("-")[0];
      return r(t("doctor.finding.toolJunctionMissing.title", { tool }), t("doctor.finding.toolJunctionMissing.hint", { tool: tool[0].toUpperCase() + tool.slice(1) }), s);
    }
    case "yarn-junction-broken":
    case "bun-junction-broken":
    case "deno-junction-broken": {
      const tool = f.code.split("-")[0];
      return r(t("doctor.finding.toolJunctionBroken.title", { tool }), t("doctor.finding.toolJunctionBroken.hint", { tool: tool[0].toUpperCase() + tool.slice(1) }), s);
    }
    case "yarn-path-missing":
    case "bun-path-missing":
    case "deno-path-missing":
      return r(t("doctor.finding.toolPathMissing.title", { tool: f.code.split("-")[0][0].toUpperCase() + f.code.split("-")[0].slice(1) }), undefined, s);
    case "bun-env-missing":
    case "deno-env-missing":
      return r(t("doctor.finding.runtimeEnvMissing.title", { subject: s }), t("doctor.finding.runtimeEnvMissing.hint"));
    case "bun-env-other":
    case "deno-env-other":
      return r(t("doctor.finding.pnpmEnvOther.title", { subject: s }), f.message);
    case "bun-modified":
    case "deno-modified": {
      const tool = f.code.split("-")[0];
      return r(t("doctor.finding.runtimeModified.title", { subject: s }), t("doctor.finding.runtimeModified.hint", { tool }));
    }
    case "yarn-launcher-missing":
      return r(t("doctor.finding.yarnLauncherMissing.title"), t("doctor.finding.yarnLauncherMissing.hint"), s);
    case "yarn-launcher-other":
      return r(t("doctor.finding.yarnLauncherOther.title"), t("doctor.finding.yarnLauncherOther.hint"), s);
    case "yarn-appdata-leftover":
      return r(t("doctor.finding.yarnAppdataLeftover.title"), t("doctor.finding.yarnAppdataLeftover.hint"), s);
    case "node-corepack-shims":
      return r(t("doctor.finding.nodeCorepackShims.title", { subject: s }), t("doctor.finding.nodeCorepackShims.hint"));
    case "node-manager-missing":
      return r(t("doctor.finding.nodeManagerMissing.title", { subject: s }), t("doctor.finding.nodeManagerMissing.hint"));
    case "node-scripts-blocked":
      return r(
        t("doctor.finding.nodeScriptsBlocked.title", { subject: s }),
        t("doctor.finding.nodeScriptsBlocked.hint", { command: f.hint ?? "" }),
      );
    case "pnpm-ignored-folder":
      return r(t("doctor.finding.pnpmIgnoredFolder.title", { subject: s }), f.message);
    case "node-junction-missing":
      return r(t("doctor.finding.nodeJunctionMissing.title"), t("doctor.finding.nodeJunctionMissing.hint"), s);
    case "node-junction-broken":
      return r(t("doctor.finding.nodeJunctionBroken.title"), t("doctor.finding.nodeJunctionBroken.hint"), s);
    case "pnpm-junction-missing":
      return r(t("doctor.finding.pnpmJunctionMissing.title"), t("doctor.finding.pnpmJunctionMissing.hint"), s);
    case "pnpm-junction-broken":
      return r(t("doctor.finding.pnpmJunctionBroken.title"), t("doctor.finding.pnpmJunctionBroken.hint"), s);
    case "node-path-missing":
      return r(
        t("doctor.finding.nodePathMissing.title"),
        t("doctor.finding.nodePathMissing.hint"),
        s,
      );
    case "node-path-shadowed":
      return r(
        t("doctor.finding.nodePathShadowed.title"),
        t("doctor.finding.nodePathShadowed.hint"),
        s,
      );
    case "node-nvm-leftover":
      return r(
        t("doctor.finding.nodeNvmLeftover.title"),
        t("doctor.finding.nodeNvmLeftover.hint"),
        s,
      );
    case "pnpm-path-missing":
      return r(t("doctor.finding.pnpmPathMissing.title"), undefined, s);
    case "pnpm-env-missing":
      return r(t("doctor.finding.pnpmEnvMissing.title", { subject: s }), t("doctor.finding.pnpmEnvMissing.hint"));
    case "pnpm-env-other":
      return r(t("doctor.finding.pnpmEnvOther.title", { subject: s }), f.message);
    case "pnpm-path-obsolete":
      return r(
        t("doctor.finding.pnpmPathObsolete.title"),
        t("doctor.finding.pnpmPathObsolete.hint"),
        s,
      );
    case "pnpm-legacy-path":
      return r(
        t("doctor.finding.pnpmLegacyPath.title"),
        t("doctor.finding.pnpmLegacyPath.hint"),
        s,
      );
    case "python-ignored-folder":
      return r(t("doctor.finding.pythonIgnoredFolder.title", { subject: s }), f.message);
    case "uv-ignored-folder":
      return r(t("doctor.finding.uvIgnoredFolder.title", { subject: s }), f.message);
    case "python-junction-missing":
      return r(t("doctor.finding.pythonJunctionMissing.title"), t("doctor.finding.pythonJunctionMissing.hint"), s);
    case "python-junction-broken":
      return r(t("doctor.finding.pythonJunctionBroken.title"), t("doctor.finding.pythonJunctionBroken.hint"), s);
    case "uv-junction-missing":
      return r(t("doctor.finding.uvJunctionMissing.title"), t("doctor.finding.uvJunctionMissing.hint"), s);
    case "uv-junction-broken":
      return r(t("doctor.finding.uvJunctionBroken.title"), t("doctor.finding.uvJunctionBroken.hint"), s);
    case "python-line-stale":
      return r(
        t("doctor.finding.pythonLineStale.title"),
        t("doctor.finding.pythonLineStale.hint"),
        s,
      );
    case "python-path-missing":
      return r(
        t("doctor.finding.pythonPathMissing.title"),
        t("doctor.finding.pythonPathMissing.hint"),
        s,
      );
    case "python-path-shadowed":
      return r(
        t("doctor.finding.pythonPathShadowed.title"),
        t("doctor.finding.pythonPathShadowed.hint"),
        s,
      );
    case "python-store-alias":
      return r(
        t("doctor.finding.pythonStoreAlias.title"),
        t("doctor.finding.pythonStoreAlias.hint"),
        s,
      );
    case "python-pip-missing":
      return r(
        t("doctor.finding.pythonPipMissing.title", { subject: s }),
        t("doctor.finding.pythonPipMissing.hint"),
      );
    case "python-home-set": {
      const [name, scope] = s.split("|");
      return r(
        scope === "system"
          ? t("doctor.finding.pythonHomeSet.titleSystem", { name })
          : t("doctor.finding.pythonHomeSet.titleUser", { name }),
        t("doctor.finding.pythonHomeSet.hint"),
        f.message,
      );
    }
    case "python-env-missing":
      return r(t("doctor.finding.pythonEnvMissing.title", { subject: s }), t("doctor.finding.pythonEnvMissing.hint"));
    case "python-env-other":
    case "uv-env-other":
      return r(t("doctor.finding.pythonEnvOther.title", { subject: s }), f.message);
    case "uv-env-missing":
      return r(t("doctor.finding.uvEnvMissing.title", { subject: s }), t("doctor.finding.uvEnvMissing.hint"));
    case "uv-path-missing":
      return r(t("doctor.finding.uvPathMissing.title"), undefined, s);
    case "python-registry-stale":
      return r(
        t("doctor.finding.pythonRegistryStale.title"),
        t("doctor.finding.pythonRegistryStale.hint"),
        s,
      );
    case "python-venv-on-current":
      return r(
        t("doctor.finding.pythonVenvOnCurrent.title"),
        t("doctor.finding.pythonVenvOnCurrent.hint"),
        s,
      );
    case "python-venv-on-patch":
      return r(
        t("doctor.finding.pythonVenvOnPatch.title"),
        t("doctor.finding.pythonVenvOnPatch.hint"),
        s,
      );
    case "python-venv-broken":
      return r(
        t("doctor.finding.pythonVenvBroken.title"),
        t("doctor.finding.pythonVenvBroken.hint"),
        s,
      );
    case "python-other-installs":
      return r(t("doctor.finding.pythonOtherInstalls.title"), t("doctor.finding.pythonOtherInstalls.hint"), s);
    case "mysql-version-mismatch":
      return r(t("doctor.finding.mysqlVersionMismatch.title", { subject: s }), f.message);
    case "mysql-ignored-folder":
      return r(t("doctor.finding.mysqlIgnoredFolder.title", { subject: s }), f.message);
    case "mailpit-ignored-folder":
      return r(t("doctor.finding.mailpitIgnoredFolder.title", { subject: s }), f.message);
    case "mysql-junction-missing":
      return r(t("doctor.finding.mysqlJunctionMissing.title"), t("doctor.finding.mysqlJunctionMissing.hint"), s);
    case "mailpit-junction-missing":
      return r(t("doctor.finding.mailpitJunctionMissing.title"), t("doctor.finding.mailpitJunctionMissing.hint"), s);
    case "mysql-junction-broken":
    case "mailpit-junction-broken":
      return r(t("doctor.finding.mysqlJunctionBroken.title"), t("doctor.finding.mysqlJunctionBroken.hint"), s);
    case "mysql-path-missing":
      return r(
        t("doctor.finding.mysqlPathMissing.title"),
        t("doctor.finding.mysqlPathMissing.hint"),
        s,
      );
    case "mysql-path-shadowed":
      return r(
        t("doctor.finding.mysqlPathShadowed.title"),
        t("doctor.finding.mysqlPathShadowed.hint"),
        s,
      );
    case "postgres-junction-missing":
      return r(t("doctor.finding.postgresJunctionMissing.title"), t("doctor.finding.postgresJunctionMissing.hint"), s);
    case "postgres-junction-broken":
      return r(t("doctor.finding.postgresJunctionBroken.title"), t("doctor.finding.postgresJunctionBroken.hint"), s);
    case "postgres-path-missing":
      return r(
        t("doctor.finding.postgresPathMissing.title"),
        t("doctor.finding.postgresPathMissing.hint"),
        s,
      );
    case "postgres-path-shadowed":
      return r(
        t("doctor.finding.postgresPathShadowed.title"),
        t("doctor.finding.postgresPathShadowed.hint"),
        s,
      );
    case "postgres-not-initialized":
      return r(
        t("doctor.finding.postgresNotInitialized.title"),
        t("doctor.finding.postgresNotInitialized.hint"),
        s,
      );
    case "postgres-port-conflict":
      return r(
        t("doctor.finding.postgresPortConflict.title"),
        t("doctor.finding.postgresPortConflict.hint"),
        s,
      );
    case "postgres-not-migrated":
      return r(
        t("doctor.finding.postgresNotMigrated.title"),
        t("doctor.finding.postgresNotMigrated.hint"),
        s,
      );
    case "postgres-windows-service-auto":
      return r(
        t("doctor.finding.postgresWindowsServiceAuto.title"),
        t("doctor.finding.postgresWindowsServiceAuto.hint"),
        s,
      );
    case "mysql-datadir-missing":
      return r(
        t("doctor.finding.mysqlDatadirMissing.title"),
        t("doctor.finding.mysqlDatadirMissing.hint"),
        s,
      );
    case "mysql-data-newer":
      return r(
        t("doctor.finding.mysqlDataNewer.title", { subject: s }),
        t("doctor.finding.mysqlDataNewer.hint"),
      );
    case "mysql-unclean-shutdown":
      return r(
        t("doctor.finding.mysqlUncleanShutdown.title"),
        t("doctor.finding.mysqlUncleanShutdown.hint"),
        s,
      );
    case "laragon-mysql-enabled":
      return r(
        t("doctor.finding.laragonMysqlEnabled.title"),
        t("doctor.finding.laragonMysqlEnabled.hint"),
        s,
      );
    case "mysql-config-outdated":
      return r(
        t("doctor.finding.mysqlConfigOutdated.title"),
        t("doctor.finding.mysqlConfigOutdated.hint"),
        s,
      );
    case "mysql-port-conflict":
      return r(t("doctor.finding.mysqlPortConflict.title"), f.hint ?? f.message, s);
    case "mailpit-port-conflict":
      return r(t("doctor.finding.mailpitPortConflict.title"), f.hint ?? f.message, s);
    case "php-smtp-not-mailpit":
      return r(
        t("doctor.finding.phpSmtpNotMailpit.title", { subject: s }),
        t("doctor.finding.phpSmtpNotMailpit.hint"),
      );
    // Web (phase 9).
    case "nginx-not-installed":
      return r(t("doctor.finding.nginxNotInstalled.title"), t("doctor.finding.nginxNotInstalled.hint"));
    case "nginx-junction-missing":
      return r(t("doctor.finding.nginxJunctionMissing.title"), t("doctor.finding.nginxJunctionMissing.hint"), s);
    case "nginx-junction-broken":
      return r(t("doctor.finding.nginxJunctionBroken.title"), t("doctor.finding.nginxJunctionBroken.hint"), s);
    case "web-port-conflict":
      return r(t("doctor.finding.webPortConflict.title"), f.hint ?? f.message, s);
    case "php-cgi-port-conflict":
      return r(t("doctor.finding.phpCgiPortConflict.title"), f.hint ?? f.message, s);
    case "nginx-config-outdated":
      return r(
        t("doctor.finding.nginxConfigOutdated.title"),
        t("doctor.finding.nginxConfigOutdated.hint"),
      );
    // Domains and trust (phase 10).
    case "dns-disabled":
      return r(
        t("doctor.finding.dnsDisabled.title"),
        t("doctor.finding.dnsDisabled.hint"),
      );
    case "dns-address-invalid":
      return r(t("doctor.finding.dnsAddressInvalid.title"), f.message, s);
    case "dns-not-responding":
      return r(
        t("doctor.finding.dnsNotResponding.title", { subject: s }),
        t("doctor.finding.dnsNotResponding.hint"),
      );
    case "dns-port-conflict":
      return r(t("doctor.finding.dnsPortConflict.title", { subject: s }), f.message);
    case "dns-nrpt-missing":
      return r(
        t("doctor.finding.dnsNrptMissing.title", { subject: s }),
        t("doctor.finding.dnsNrptMissing.hint"),
      );
    case "dns-nrpt-other-server":
      return r(t("doctor.finding.dnsNrptOtherServer.title"), f.message);
    case "dns-nrpt-gpo":
      return r(
        t("doctor.finding.dnsNrptGpo.title"),
        t("doctor.finding.dnsNrptGpo.hint"),
      );
    case "dns-nrpt-port":
      return r(t("doctor.finding.dnsNrptPort.title"), t("doctor.finding.dnsNrptPort.hint"), s);
    case "dns-windows-resolve-failed":
      return r(t("doctor.finding.dnsWindowsResolveFailed.title", { subject: s }), f.message);
    case "php-ca-bundle-missing":
      return r(
        t("doctor.finding.phpCaBundleMissing.title"),
        t("doctor.finding.phpCaBundleMissing.hint"),
        s,
      );
    case "php-ca-bundle-outdated":
      return r(t("doctor.finding.phpCaBundleOutdated.title"), t("doctor.finding.phpCaBundleOutdated.hint"), s);
    case "php-ca-profile-old":
      return r(
        t("doctor.finding.phpCaProfileOld.title"),
        t("doctor.finding.phpCaProfileOld.hint"),
        s,
      );
    case "node-ca-env-missing":
      return r(t("doctor.finding.nodeCaEnvMissing.title"), t("doctor.finding.nodeCaEnvMissing.hint"));
    case "node-ca-env-other":
      return r(t("doctor.finding.nodeCaEnvOther.title"), f.message);
    case "hosts-names-missing":
      return r(
        t("doctor.finding.hostsNamesMissing.title"),
        t("doctor.finding.hostsNamesMissing.hint"),
        s,
      );
    case "hosts-block-missing":
      return r(
        t("doctor.finding.hostsBlockMissing.title"),
        t("doctor.finding.hostsBlockMissing.hint"),
        s,
      );
    case "hosts-writable":
      return r(
        t("doctor.finding.hostsWritable.title"),
        t("doctor.finding.hostsWritable.hint"),
        s,
      );
    case "ssl-ca-missing":
      return r(t("doctor.finding.sslCaMissing.title"), t("doctor.finding.sslCaMissing.hint"));
    case "ssl-ca-foreign":
      return r(
        t("doctor.finding.sslCaForeign.title", { subject: s }),
        t("doctor.finding.sslCaForeign.hint"),
      );
    case "ssl-ca-not-trusted":
      return r(
        t("doctor.finding.sslCaNotTrusted.title"),
        t("doctor.finding.sslCaNotTrusted.hint"),
        s,
      );
    case "ssl-ca-expiring":
      return r(t("doctor.finding.sslCaExpiring.title"), f.message);
    case "ssl-cert-missing":
      return r(t("doctor.finding.sslCertMissing.title", { subject: s }), t("doctor.finding.sslCertMissing.hint"));
    case "ssl-cert-expiring":
      return r(t("doctor.finding.sslCertExpiring.title", { subject: s }), t("doctor.finding.sslCertExpiring.hint"));
    case "ssl-cert-expired":
      return r(t("doctor.finding.sslCertExpired.title", { subject: s }), t("doctor.finding.sslCertExpired.hint"));
    case "ssl-cert-names":
      return r(t("doctor.finding.sslCertNames.title", { subject: s }), t("doctor.finding.sslCertNames.hint"));
    case "ssl-cert-other-ca":
      return r(t("doctor.finding.sslCertOtherCa.title", { subject: s }), t("doctor.finding.sslCertOtherCa.hint"));
    case "share-cloudflared-unsigned":
      return r(
        t("doctor.finding.shareCloudflaredUnsigned.title", { subject: s }),
        t("doctor.finding.shareCloudflaredUnsigned.hint"),
      );
    case "share-down":
      return r(t("doctor.finding.shareDown.title", { subject: s }), t("doctor.finding.shareDown.hint"));
    case "new-project-stopped":
      return r(t("doctor.finding.newProjectStopped.title", { subject: s }), t("doctor.finding.newProjectStopped.hint", { message: f.message }));
    case "site-root-missing":
      return r(t("doctor.finding.siteRootMissing.title", { subject: s }), f.message);
    case "site-php-missing":
      return r(t("doctor.finding.sitePhpMissing.title", { subject: s }), f.message);
    case "site-php-mismatch":
      return r(t("doctor.finding.sitePhpMismatch.title", { subject: s }), f.message);
    case "site-domain-duplicate":
      return r(t("doctor.finding.siteDomainDuplicate.title", { subject: s }), f.message);
    case "site-bad-name":
      return r(t("doctor.finding.siteBadName.title", { subject: s }), t("doctor.finding.siteBadName.hint"));
    case "web-laragon-nginx":
      return r(
        t("doctor.finding.webLaragonNginx.title"),
        t("doctor.finding.webLaragonNginx.hint"),
        s,
      );
    case "conflict-windows-service":
      return f.severity === "info"
        ? r(t("doctor.finding.conflictWindowsServiceManual.title", { name: s }))
        : r(
            t("doctor.finding.conflictWindowsService.title", { name: s }),
            t("doctor.finding.conflictWindowsService.hint", { command: findingCommand(f) ?? "" }),
          );
    case "conflict-laragon-running":
      return r(t("doctor.finding.conflictLaragonRunning.title"), t("doctor.finding.conflictLaragonRunning.hint"), s);
    case "conflict-laragon-autostart":
      return r(t("doctor.finding.conflictLaragonAutostart.title"), t("doctor.finding.conflictLaragonAutostart.hint"), s);
    case "conflict-chocolatey":
      return f.severity === "info"
        ? r(t("doctor.finding.conflictChocolateyNote.title"), undefined, s)
        : r(t("doctor.finding.conflictChocolatey.title"), t("doctor.finding.conflictPackageManager.hint"), s);
    case "conflict-scoop":
      return f.severity === "info"
        ? r(t("doctor.finding.conflictScoopNote.title"), undefined, s)
        : r(t("doctor.finding.conflictScoop.title"), t("doctor.finding.conflictPackageManager.hint"), s);
    case "conflict-port-reserved":
      return r(t("doctor.finding.conflictPortReserved.title", { port: s }), t("doctor.finding.conflictPortReserved.hint"));
    case "conflict-path-shadowed":
      return r(t("doctor.finding.conflictPathShadowed.title"), t("doctor.finding.conflictPathShadowed.hint"), s);
    case "override-orphan":
      return r(
        t("doctor.finding.overrideOrphan.title"),
        t("doctor.finding.overrideOrphan.hint"),
        s,
      );
    default:
      return r(f.message, f.hint);
  }
}

const FIX_LABEL: Record<Fix, TextKey> = {
  "add-current-to-user-path": "doctor.fix.addCurrentToUserPath",
  integrate: "doctor.fix.integrate",
  "migrate-nvm": "doctor.fix.migrateNvm",
  "migrate-layout": "doctor.fix.migrateLayout",
  "migrate-composer": "doctor.fix.migrateComposer",
  "repair-git": "doctor.fix.repairGit",
  "repair-root": "doctor.fix.repairRoot",
  "integrate-root-here": "doctor.fix.integrateRootHere",
};

export function fixLabel(f: Fix): string {
  return getT()(FIX_LABEL[f]);
}
