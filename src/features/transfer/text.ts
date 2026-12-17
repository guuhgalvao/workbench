// The codes of the core, in the words of the catalog `transfer`.
import { getT } from "../../lib/i18n";
import type { Item } from "../setup/api";
import type { LeftOut, Note, Refusal } from "./api";

const NOTES = {
  "import-unknown-key": "transfer.notes.unknownKey",
  "import-path-outside": "transfer.notes.pathOutside",
  "import-version-replaced": "transfer.notes.versionReplaced",
  "import-version-missing": "transfer.notes.versionMissing",
  "import-catalog-unavailable": "transfer.notes.catalog",
  "import-override-later": "transfer.notes.overrideLater",
  "import-shell-hook": "transfer.notes.shellHook",
  "import-vcredist": "transfer.notes.vcredist",
  "import-php-ini": "transfer.notes.phpIni",
  "import-restart": "transfer.notes.restart",
  "import-other-root": "transfer.notes.otherRoot",
} as const;

const REFUSALS = {
  "import-not-settings": "transfer.refused.notSettings",
  "import-newer": "transfer.refused.newer",
  "import-too-large": "transfer.refused.tooLarge",
  "import-profile-refused": "transfer.refused.profile",
  "import-bad-value": "transfer.refused.badValue",
} as const;

const LEFT_OUT = {
  secrets: "transfer.leftOut.secrets",
  "nginx-extra": "transfer.leftOut.nginxExtra",
  "site-outside": "transfer.leftOut.siteOutside",
  "path-outside": "transfer.leftOut.pathOutside",
  "profile-setting": "transfer.leftOut.profileSetting",
  "app-setting": "transfer.leftOut.appSetting",
} as const;

/** `active:node`, `site:shop`, `setting:web.httpPort`. */
export function conflictText(id: string): string {
  const t = getT();
  const [kind, name] = [id.slice(0, id.indexOf(":")), id.slice(id.indexOf(":") + 1)];
  if (kind === "active") return t("transfer.conflict.active", { name: t(`setup.items.${name as Item}`) });
  if (kind === "site") return t("transfer.conflict.site", { name });
  return t("transfer.conflict.setting", { name });
}

export function noteText(n: Note): string {
  const key = NOTES[n.code as keyof typeof NOTES];
  return key ? getT()(key, { subject: n.subject }) : `${n.code} ${n.subject}`;
}

export function leftOutText(l: LeftOut): string {
  const key = LEFT_OUT[l.kind as keyof typeof LEFT_OUT];
  return key ? getT()(key, { count: l.count }) : l.kind;
}

export function refusalText(e: unknown): { title: string; detail?: string } {
  const t = getT();
  const r = e as Partial<Refusal>;
  const key = r.code ? REFUSALS[r.code as keyof typeof REFUSALS] : undefined;
  return key
    ? { title: t(key), detail: r.message }
    : { title: t("transfer.import.failed"), detail: r.message ?? String(e) };
}
