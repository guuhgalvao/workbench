// The languages of the interface (phase 17): a small runtime of our own over
// catalogs in the "i18next JSON v4" format, the one translation platforms
// (Crowdin, Weblate, Lokalise) read, so a new language is one translated
// folder of src/locales:
//
//   src/locales/<tag>/<area>.json   nested keys, `{{name}}` for values and
//                                   `_zero`/`_one`/`_two`/`_few`/`_many`/
//                                   `_other` suffixes for the plurals (CLDR,
//                                   chosen by Intl.PluralRules).
//
// pt-BR and en are complete and go in the bundle; any other language is
// loaded by import() when chosen, and what it misses falls back to English.
// `app.json` is the Rust side's (tray, task dialogs) and is not loaded here.
//
// The keys are typed from the pt-BR files: a wrong key does not compile.
// `node scripts/phase17/texts.mjs parity` checks the other languages.

import { createElement, Fragment, isValidElement, cloneElement, type ReactElement, type ReactNode } from "react";
import { useSyncExternalStore } from "react";

import type cleanup from "../locales/pt-BR/cleanup.json";
import type clis from "../locales/pt-BR/clis.json";
import type common from "../locales/pt-BR/common.json";
import type dashboard from "../locales/pt-BR/dashboard.json";
import type databases from "../locales/pt-BR/databases.json";
import type doctor from "../locales/pt-BR/doctor.json";
import type git from "../locales/pt-BR/git.json";
import type java from "../locales/pt-BR/java.json";
import type mail from "../locales/pt-BR/mail.json";
import type node from "../locales/pt-BR/node.json";
import type php from "../locales/pt-BR/php.json";
import type projects from "../locales/pt-BR/projects.json";
import type python from "../locales/pt-BR/python.json";
import type settings from "../locales/pt-BR/settings.json";
import type setup from "../locales/pt-BR/setup.json";
import type transfer from "../locales/pt-BR/transfer.json";
import type versions from "../locales/pt-BR/versions.json";
import type web from "../locales/pt-BR/web.json";

/** The catalogs of the front, by area (one line per file of pt-BR). */
type Catalog = {
  cleanup: typeof cleanup;
  clis: typeof clis;
  common: typeof common;
  dashboard: typeof dashboard;
  databases: typeof databases;
  doctor: typeof doctor;
  git: typeof git;
  mail: typeof mail;
  node: typeof node;
  php: typeof php;
  projects: typeof projects;
  python: typeof python;
  java: typeof java;
  settings: typeof settings;
  setup: typeof setup;
  transfer: typeof transfer;
  versions: typeof versions;
  web: typeof web;
};

type PluralForm = "zero" | "one" | "two" | "few" | "many" | "other";
type StripPlural<K extends string> = K extends `${infer B}_${PluralForm}` ? B : K;
type Leaves<T, P extends string> = {
  [K in keyof T & string]: T[K] extends string ? `${P}${StripPlural<K>}` : Leaves<T[K], `${P}${K}.`>;
}[keyof T & string];

/** A text of the interface: `"common.actions.cancel"`. */
export type TextKey = { [A in keyof Catalog & string]: Leaves<Catalog[A], `${A}.`> }[keyof Catalog & string];
export type Params = Record<string, string | number>;

type Texts = Map<string, string>;
type Module = { default: Record<string, unknown> };

/** The reference language (complete, the types come from it). */
export const REFERENCE = "pt-BR";
/** The language of the missing texts. */
export const FALLBACK = "en";

const bundled = import.meta.glob<Module>(
  ["../locales/pt-BR/*.json", "../locales/en/*.json", "!../locales/*/app.json"],
  { eager: true },
);
const lazy = import.meta.glob<Module>([
  "../locales/*/*.json",
  "!../locales/pt-BR/*.json",
  "!../locales/en/*.json",
  "!../locales/*/app.json",
]);

const parse = (path: string) => {
  const m = path.match(/locales\/([^/]+)\/([^/]+)\.json$/);
  return m ? { tag: m[1], area: m[2] } : null;
};

function flatten(obj: Record<string, unknown>, prefix: string, out: Texts) {
  for (const [k, v] of Object.entries(obj)) {
    if (v && typeof v === "object") flatten(v as Record<string, unknown>, `${prefix}${k}.`, out);
    else if (typeof v === "string") out.set(`${prefix}${k}`, v);
  }
  return out;
}

const catalogs = new Map<string, Texts>();
for (const [path, mod] of Object.entries(bundled)) {
  const p = parse(path);
  if (!p) continue;
  const texts = catalogs.get(p.tag) ?? new Map();
  flatten(mod.default, `${p.area}.`, texts);
  catalogs.set(p.tag, texts);
}

/** Every language there is a folder for, pt-BR and en first. */
export const LANGUAGES: string[] = [
  ...new Set([REFERENCE, FALLBACK, ...Object.keys(lazy).flatMap((p) => parse(p)?.tag ?? [])]),
];

async function load(tag: string) {
  if (catalogs.has(tag)) return;
  const texts: Texts = new Map();
  const files = Object.entries(lazy).filter(([p]) => parse(p)?.tag === tag);
  for (const [path, get] of files) {
    const mod = await get();
    flatten(mod.default, `${parse(path)!.area}.`, texts);
  }
  catalogs.set(tag, texts);
}

/** The closest language there is: the same tag, else the same language
 *  (`pt-PT` → `pt-BR`), else English. */
export function closest(tag: string | undefined | null): string {
  if (!tag) return FALLBACK;
  const lower = tag.toLowerCase();
  const primary = lower.split(/[-_]/)[0];
  return (
    LANGUAGES.find((l) => l.toLowerCase() === lower) ??
    LANGUAGES.find((l) => l.toLowerCase().split("-")[0] === primary) ??
    FALLBACK
  );
}

// ------------------------------------------------------------------ state

declare global {
  interface Window {
    /** The language in use, set by the app before the page runs. */
    __WB_LANG?: string;
    /** The language of Windows (for "Usar o idioma do Windows"). */
    __WB_SYSTEM_LANG?: string;
  }
}

function initial(): string {
  const fromUrl = import.meta.env.DEV ? new URLSearchParams(location.search).get("lang") : null;
  return closest(fromUrl ?? window.__WB_LANG ?? navigator.language);
}

let current = initial();
if (!catalogs.has(current)) current = FALLBACK; // a lazy one: loaded by setLanguage
document.documentElement.lang = current;
const listeners = new Set<() => void>();

/** The language in use. */
export const getLanguage = () => current;

/** The language of Windows, as the app saw it (the browser's outside it). */
export const systemLanguage = () => closest(window.__WB_SYSTEM_LANG ?? navigator.language);

/** Switches the language of the page (the app's setting is `set_language`). */
export async function setLanguage(tag: string) {
  const next = closest(tag);
  await load(next);
  if (next === current) return;
  current = next;
  document.documentElement.lang = next;
  listeners.forEach((l) => l());
}

// The first language may be one that is loaded on demand.
if (initial() !== current) void setLanguage(initial());

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

/** The language a setting stands for ("system": the one of Windows). */
export const settingLanguage = (setting: string | undefined) =>
  !setting || setting === "system" ? systemLanguage() : closest(setting);

/** The language in use, re-rendering on a change. */
export const useLanguage = () => useSyncExternalStore(subscribe, getLanguage);

// -------------------------------------------------------------- translate

const rules = new Map<string, Intl.PluralRules>();
const ruleOf = (tag: string) => {
  let r = rules.get(tag);
  if (!r) rules.set(tag, (r = new Intl.PluralRules(tag)));
  return r;
};

function lookup(tag: string, key: string): string | undefined {
  return catalogs.get(tag)?.get(key) ?? (tag === FALLBACK ? undefined : catalogs.get(FALLBACK)?.get(key));
}

/** Replaces `{{name}}` by the values. */
export function fill(text: string, params?: Params): string {
  if (!params) return text;
  return text.replace(/\{\{\s*(\w+)\s*\}\}/g, (all, name: string) =>
    name in params ? String(params[name]) : all,
  );
}

/** The text of `key` in `tag`. With a numeric `count`, the plural form:
 *  an explicit `_zero` wins for 0 (pt-BR keeps "0 erros"), else the CLDR
 *  category of the language, else `_other`. */
export function translate(tag: string, key: TextKey, params?: Params): string {
  let text: string | undefined;
  const count = params?.count;
  if (typeof count === "number") {
    if (count === 0) text = lookup(tag, `${key}_zero`);
    text ??= lookup(tag, `${key}_${ruleOf(tag).select(count)}`) ?? lookup(tag, `${key}_other`);
  }
  text ??= lookup(tag, key);
  if (text === undefined) {
    if (import.meta.env.DEV) console.warn(`i18n: no text for ${key}`);
    return key;
  }
  return fill(text, params);
}

export type T = (key: TextKey, params?: Params) => string;

/** For code outside components (the texts of src/lib/text.ts): the
 *  language in use at the call. The app re-renders on a change. */
export const getT = (): T => (key, params) => translate(current, key, params);

/** For components. */
export function useT(): T {
  const tag = useLanguage();
  return (key, params) => translate(tag, key, params);
}

/** A text with elements inside: `<code>{{path}}</code> não existe` with
 *  `components={{ code: <code /> }}`. The tags are the keys of
 *  `components`; anything else is text. */
export function Trans({ text, components }: { text: string; components: Record<string, ReactElement> }) {
  const parts: ReactNode[] = [];
  const re = /<(\w+)>(.*?)<\/\1>/gs;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(text))) {
    if (m.index > last) parts.push(text.slice(last, m.index));
    const el = components[m[1]];
    parts.push(
      el && isValidElement(el)
        ? cloneElement(el as ReactElement<{ children?: ReactNode }>, { key: i++ }, m[2])
        : m[0],
    );
    last = re.lastIndex;
  }
  if (last < text.length) parts.push(text.slice(last));
  return createElement(Fragment, null, ...parts);
}

/** The name of a language in itself: "Português (Brasil)", "English". */
export function nativeName(tag: string): string {
  try {
    const n = new Intl.DisplayNames([tag], { type: "language" }).of(tag) ?? tag;
    return n.charAt(0).toLocaleUpperCase(tag) + n.slice(1);
  } catch {
    return tag;
  }
}
