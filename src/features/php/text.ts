// The texts of the PHP profile: the deviations of a php.ini, the problems
// of a profile draft, what was not applied, the build labels.
import type { NotApplied } from "../../lib/api";
import { getT } from "../../lib/i18n";
import type { Deviation } from "../doctor/api";
import type { Issue, Item } from "./api";

export function deviationText(d: Deviation): string {
  const t = getT();
  switch (d.kind) {
    case "ini-missing":
      return t("php.deviations.iniMissing");
    case "missing-extension":
      return t("php.deviations.missingExtension", { name: d.name });
    case "missing-zend-extension":
      return t("php.deviations.missingZendExtension", { name: d.name });
    case "built-in-zend-extension":
      return t("php.deviations.builtInZendExtension", { name: d.name });
    case "value-differs":
      return d.found === null
        ? t("php.deviations.valueUnset", { key: d.key, expected: d.expected })
        : t("php.deviations.valueDiffers", { key: d.key, found: d.found, expected: d.expected });
    case "should-be-commented":
      return t("php.deviations.shouldBeCommented", { key: d.key, value: d.value });
    case "extra-extension":
      return t("php.deviations.extraExtension", { name: d.name });
    case "override-setting":
    case "override-extension":
      return t("php.deviations.versionSetting", { text: overrideText(d) });
  }
}

/** An item of a version's overrides, without "ajuste da versão:". */
export function overrideText(d: Deviation): string {
  const t = getT();
  switch (d.kind) {
    case "override-setting":
      return d.profile === null
        ? t("php.deviations.overrideSettingNew", { key: d.key, value: d.value })
        : t("php.deviations.overrideSetting", { key: d.key, value: d.value, profile: d.profile });
    case "override-extension":
      return d.on
        ? t("php.deviations.overrideExtensionOn", { name: d.name })
        : t("php.deviations.overrideExtensionOff", { name: d.name });
    default:
      return deviationText(d);
  }
}

/** A problem of the profile draft (`profile_edit::Issue`). */
export function issueText(i: Issue): string {
  const t = getT();
  switch (i.code) {
    case "bad-key":
      return t("php.issues.badKey", { key: i.key });
    case "managed-path":
      return t("php.issues.managedPath", { key: i.key });
    case "newline":
      return t("php.issues.newline", { key: i.key });
    case "bad-value":
      return t("php.issues.badValue", { key: i.key });
    case "absolute-path":
      return t("php.issues.absolutePath", { key: i.key });
    case "unknown-key":
      return t("php.issues.unknownKey", { key: i.key });
    case "post-smaller-than-upload":
      return t("php.issues.postSmallerThanUpload");
    case "memory-smaller-than-post":
      return t("php.issues.memorySmallerThanPost");
    default:
      return i.message;
  }
}

/** "memory_limit" or "extensão sockets". */
export function itemText(i: Item): string {
  return i.kind === "setting" ? i.name : getT()("php.item.extension", { name: i.name });
}

/** "php-8.3.36-1-nts-Win32-vs16-x64" → "PHP 8.3.36-1". */
export function buildLabel(name: string) {
  const m = /^php-(\d+\.\d+\.\d+(?:-\d+)?)-/i.exec(name);
  return m ? `PHP ${m[1]}` : name;
}

/** Why something of the profile was not applied. */
export function notAppliedText(n: NotApplied): string {
  const t = getT();
  const item = n.item.replace(/^extension=/, "").replace(/^zend_extension=/, "");
  switch (n.reason) {
    case "dll-missing":
      return t("php.notApplied.dllMissing", { item, dll: n.dll });
    case "pecl-unavailable":
      return t("php.notApplied.peclUnavailable", { item });
    case "pecl-failed":
      return t("php.notApplied.peclFailed", { item, message: n.message });
    case "template-missing":
      return t("php.notApplied.templateMissing", { path: n.path });
    case "cacert-missing":
      return t("php.notApplied.cacertMissing", { path: n.path });
  }
}
