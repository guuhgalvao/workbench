// The common PHP settings of the "Perfil do PHP" screen: groups, labels and
// help (from the catalog, php.settings). Their types and the validation come
// from the core (`profile_edit::KNOWN_SETTINGS`), listed in `ProfileView.known`.
import { getT, type TextKey } from "../../lib/i18n";

export type SettingInfo = {
  key: string;
  label: string;
  help?: string;
  /** Unit after a number field ("s", "MB"). */
  unit?: string;
  /** Presets of a text field (`error_reporting`, `opcache.jit`). */
  presets?: { value: string; label: string }[];
  /** Labels of the choices of a "choice" setting. */
  choiceLabels?: Record<string, string>;
};

export type SettingGroup = { title: string; items: SettingInfo[] };

type Spec = {
  id: string;
  items: { key: string; id: string; unit?: string; presets?: [string, string][]; choices?: [string, string][] }[];
};

const SPEC: Spec[] = [
  {
    id: "resources",
    items: [
      { key: "memory_limit", id: "memoryLimit" },
      { key: "max_execution_time", id: "maxExecutionTime", unit: "s" },
      { key: "max_input_time", id: "maxInputTime", unit: "s" },
      { key: "max_input_vars", id: "maxInputVars" },
    ],
  },
  {
    id: "uploads",
    items: [
      { key: "upload_max_filesize", id: "uploadMaxFilesize" },
      { key: "post_max_size", id: "postMaxSize" },
      { key: "file_uploads", id: "fileUploads" },
      { key: "max_file_uploads", id: "maxFileUploads" },
    ],
  },
  {
    id: "errors",
    items: [
      { key: "display_errors", id: "displayErrors" },
      { key: "display_startup_errors", id: "displayStartupErrors" },
      { key: "log_errors", id: "logErrors" },
      { key: "error_reporting", id: "errorReporting", presets: [["E_ALL", "eAll"], ["E_ALL & ~E_DEPRECATED & ~E_STRICT", "eAllNoDeprecated"], ["E_ALL & ~E_NOTICE", "eAllNoNotice"]] },
      { key: "zend.assertions", id: "zendAssertions", choices: [["1", "assertOn"], ["0", "assertOff"], ["-1", "assertRemoved"]] },
    ],
  },
  {
    id: "dateSession",
    items: [
      { key: "date.timezone", id: "dateTimezone" },
      { key: "session.gc_maxlifetime", id: "sessionGcMaxlifetime", unit: "s" },
      { key: "session.cookie_lifetime", id: "sessionCookieLifetime", unit: "s" },
    ],
  },
  {
    id: "opcache",
    items: [
      { key: "opcache.enable", id: "opcacheEnable" },
      { key: "opcache.enable_cli", id: "opcacheEnableCli" },
      { key: "opcache.validate_timestamps", id: "opcacheValidateTimestamps" },
      { key: "opcache.revalidate_freq", id: "opcacheRevalidateFreq", unit: "s" },
      { key: "opcache.memory_consumption", id: "opcacheMemoryConsumption", unit: "MB" },
      { key: "opcache.max_accelerated_files", id: "opcacheMaxAcceleratedFiles" },
      { key: "opcache.jit", id: "opcacheJit", presets: [["disable", "jitDisable"], ["tracing", "jitTracing"], ["function", "jitFunction"]] },
      { key: "opcache.jit_buffer_size", id: "opcacheJitBufferSize" },
    ],
  },
  {
    id: "others",
    items: [
      { key: "short_open_tag", id: "shortOpenTag" },
      { key: "allow_url_fopen", id: "allowUrlFopen" },
      { key: "default_charset", id: "defaultCharset" },
      { key: "output_buffering", id: "outputBuffering" },
      { key: "realpath_cache_size", id: "realpathCacheSize" },
    ],
  },
  {
    id: "mail",
    items: [
      { key: "SMTP", id: "smtp" },
      { key: "smtp_port", id: "smtpPort" },
    ],
  },
];

const HELP = new Set(["memoryLimit", "maxExecutionTime", "maxInputTime", "maxInputVars", "postMaxSize", "logErrors", "sessionCookieLifetime", "opcacheValidateTimestamps", "outputBuffering", "smtp", "smtpPort"]);

/** The groups in the language in use. */
export function settingGroups(): SettingGroup[] {
  const t = getT();
  return SPEC.map((g) => ({
    title: t(`php.settings.groups.${g.id}` as TextKey),
    items: g.items.map((i) => ({
      key: i.key,
      label: t(`php.settings.items.${i.id}.label` as TextKey),
      help: HELP.has(i.id) ? t(`php.settings.items.${i.id}.help` as TextKey) : undefined,
      unit: i.unit,
      presets: i.presets?.map(([value, id]) => ({ value, label: t(`php.settings.presets.${id}` as TextKey) })),
      choiceLabels: i.choices
        ? Object.fromEntries(i.choices.map(([value, id]) => [value, t(`php.settings.choices.${id}` as TextKey)]))
        : undefined,
    })),
  }));
}

export const KNOWN_KEYS = new Set(SPEC.flatMap((g) => g.items.map((i) => i.key)));

/** php.ini booleans: On/1/true/yes. */
export function isOn(v: string | undefined) {
  return ["on", "1", "true", "yes"].includes((v ?? "").trim().toLowerCase());
}

/** "2048M" → { n: "2048", unit: "M" }; "-1" → unlimited. */
export function splitSize(v: string): { n: string; unit: "" | "K" | "M" | "G" } {
  const m = /^\s*(-?\d+)\s*([KMGkmg]?)\s*$/.exec(v);
  if (!m) return { n: v, unit: "" };
  return { n: m[1], unit: m[2].toUpperCase() as "" | "K" | "M" | "G" };
}

/** Time zones of the WebView2 (IANA), for the date.timezone list. */
export function timeZones(): string[] {
  const intl = Intl as unknown as { supportedValuesOf?: (k: string) => string[] };
  try {
    return intl.supportedValuesOf?.("timeZone") ?? [];
  } catch {
    return [];
  }
}
