// Sample data for `npm run dev`: the PHP screens: the builds, the extensions,
// php.ini and the profile (phases 5 and 6). Loaded by lib/mock.ts, only in a
// plain browser.
import { names, root, snapshot, UNHANDLED, wait, win } from "../../lib/mock";
import type {
  ApplyAllPlan,
  BuildDetails,
  Draft,
  ExtensionsView,
  IniEdit,
  Issue,
  Known,
  ProfileSave,
  ProfileView,
} from "./api";

const exts = [
  "bcmath", "curl", "exif", "fileinfo", "gd", "gettext", "intl", "mbstring", "mysqli",
  "openssl", "pdo_mysql", "pdo_pgsql", "pdo_sqlite", "pgsql", "sodium", "zip",
];

function details(name: string): BuildDetails {
  const is83 = name.includes("8.3.36");
  return {
    name,
    dir: `${root}\\bin\\php\\${name}`,
    ini: `${root}\\bin\\php\\${name}\\php.ini`,
    report_error: null,
    report: {
      ini: `${root}\\bin\\php\\${name}\\php.ini`,
      ini_exists: true,
      extensions: [
        ...exts.map((e) => ({
          name: e,
          file: name.startsWith("php-7.4") && e === "gd" ? "gd2" : e,
          kind: "regular" as const,
          state: is83 && e === "intl" ? ("missing" as const) : ("enabled" as const),
        })),
        { name: "msgpack", file: "msgpack", kind: "pecl", state: is83 ? "missing" : "enabled" },
        {
          name: "opcache",
          file: "opcache",
          kind: "zend",
          state: name.includes("8.5") ? "built-in" : "enabled",
        },
      ],
      extra: is83 ? ["sockets"] : [],
      deviations: is83
        ? [{ kind: "value-differs", key: "memory_limit", expected: "2048M", found: "128M" }]
        : [],
    },
  };
}

function extensions(name: string): ExtensionsView {
  const d = details(name).report!;
  const profile = d.extensions.map((e) => ({
    name: e.file,
    profile: true,
    zend: e.kind === "zend",
    state:
      e.state === "built-in"
        ? ("built-in" as const)
        : e.state === "missing"
          ? e.kind === "pecl"
            ? ("unavailable" as const)
            : ("disabled" as const)
          : ("enabled" as const),
    override: null,
  }));
  return {
    name,
    version: names.find((n) => n[0] === name)?.[1] ?? "?",
    profile_error: null,
    extensions: [
      ...profile,
      ...["bz2", "ffi", "ftp", "gmp", "ldap", "soap", "sockets", "tidy"].map((n) => ({
        name: n,
        profile: false,
        zend: false,
        state: d.extra.includes(n) ? ("enabled" as const) : ("disabled" as const),
        override: n === "sockets" && d.extra.includes(n) ? true : null,
      })),
    ],
  };
}

function iniEdit(name: string, action: { kind: string; ext?: string; on?: boolean }): IniEdit {
  const ini = win(root, "bin", "php", name, "php.ini");
  if (action.kind === "toggle")
    return {
      build: name,
      ini,
      label: `${action.on ? "enable" : "disable"}-${action.ext}`,
      hunks: [
        {
          old_start: 965,
          new_start: 965,
          lines: [
            { kind: "same", text: ";extension=soap" },
            { kind: action.on ? "removed" : "added", text: `;extension=${action.ext}` },
            { kind: action.on ? "added" : "removed", text: `extension=${action.ext}` },
            { kind: "same", text: "extension=sodium" },
          ],
        },
      ],
      not_applied: [],
      dropped: [],
      dropped_extensions: [],
      pecl: [],
      override: {
        build: name,
        path: win(root, "etc", "php", "overrides", `${name}.json`),
        trashed: false,
        hunks: [
          {
            old_start: 1,
            new_start: 1,
            lines: [
              { kind: "added", text: "{" },
              { kind: "added", text: '  "schemaVersion": 1,' },
              { kind: "added", text: `  "build": "${name}",` },
              { kind: "added", text: `  "extensions": { "${action.ext}": ${action.on} },` },
              { kind: "added", text: '  "settings": {}' },
              { kind: "added", text: "}" },
            ],
          },
        ],
      },
    };
  return {
    build: name,
    ini,
    label: "apply-profile",
    hunks: [
      {
        old_start: 443,
        new_start: 443,
        lines: [
          { kind: "same", text: "" },
          { kind: "removed", text: "memory_limit = 128M" },
          { kind: "added", text: "memory_limit = 2048M" },
          { kind: "same", text: "" },
        ],
      },
    ],
    not_applied: [
      {
        item: "extension=msgpack",
        reason: "pecl-unavailable",
        url: "https://downloads.php.net/~windows/pecl/releases/msgpack/3.0.1/php_msgpack-3.0.1-8.3-nts-vs16-x64.zip",
      },
    ],
    dropped: [{ kind: "value-differs", key: "memory_limit", expected: "2048M", found: "128M" }],
    dropped_extensions: ["sockets"],
    pecl: [],
    override: null,
  };
}

// ------------------------------------------------------------- profile (phase 6)

const profileSettings: Record<string, string> = {
  memory_limit: "2048M",
  upload_max_filesize: "2G",
  post_max_size: "2G",
  max_execution_time: "36000",
  max_input_time: "600",
  max_input_vars: "5000",
  "session.gc_maxlifetime": "36000",
  "date.timezone": "America/Sao_Paulo",
  display_errors: "On",
  display_startup_errors: "On",
  log_errors: "On",
  error_reporting: "E_ALL",
  "zend.assertions": "1",
  "opcache.enable": "1",
  "opcache.enable_cli": "0",
  "opcache.validate_timestamps": "1",
  "opcache.revalidate_freq": "0",
  "opcache.memory_consumption": "256",
  "opcache.max_accelerated_files": "20000",
};

let savedDraft: Draft = {
  settings: profileSettings,
  extensions: [...exts, "msgpack", "opcache"],
  commentOut: ["sendmail_path"],
};

const knownKinds: [string, Known["kind"]][] = [
  ["memory_limit", "size"],
  ["max_execution_time", "seconds"],
  ["max_input_time", "seconds"],
  ["max_input_vars", "number"],
  ["upload_max_filesize", "size"],
  ["post_max_size", "size"],
  ["file_uploads", "bool"],
  ["max_file_uploads", "number"],
  ["display_errors", "bool"],
  ["display_startup_errors", "bool"],
  ["log_errors", "bool"],
  ["error_reporting", "text"],
  ["zend.assertions", "choice"],
  ["date.timezone", "text"],
  ["session.gc_maxlifetime", "seconds"],
  ["session.cookie_lifetime", "seconds"],
  ["opcache.enable", "bool"],
  ["opcache.enable_cli", "bool"],
  ["opcache.validate_timestamps", "bool"],
  ["opcache.revalidate_freq", "seconds"],
  ["opcache.memory_consumption", "number"],
  ["opcache.max_accelerated_files", "number"],
  ["opcache.jit", "text"],
  ["opcache.jit_buffer_size", "size"],
  ["short_open_tag", "bool"],
  ["allow_url_fopen", "bool"],
  ["default_charset", "text"],
  ["output_buffering", "text"],
  ["realpath_cache_size", "size"],
];

function profileView(): ProfileView {
  const builds = snapshot().builds;
  const all = builds.map((b) => b.name);
  return {
    path: win(root, "etc", "php", "profile.json"),
    draft: savedDraft,
    paths: {
      extension_dir: "{versionDir}/ext",
      error_log: "{root}/data/logs/php_errors.log",
      "session.save_path": "{root}/tmp/php",
      upload_tmp_dir: "{root}/tmp/php",
      sys_temp_dir: "{root}/tmp/php",
      "curl.cainfo": "{root}/etc/ssl/cacert-workbench.pem",
      "openssl.cafile": "{root}/etc/ssl/cacert-workbench.pem",
    },
    pecl: [{ name: "msgpack", version: "3.0.1" }],
    zend: [{ name: "opcache", builtInFrom: "8.5" }],
    extension_name_by_version: { gd: { "<8.0": "gd2" } },
    known: knownKinds.map(([key, kind]) => ({
      key,
      kind,
      choices: key === "zend.assertions" ? ["1", "0", "-1"] : [],
    })),
    available: [
      ...savedDraft.extensions.map((n) => ({
        name: n,
        in_profile: true,
        kind: n === "msgpack" ? ("pecl" as const) : n === "opcache" ? ("zend" as const) : ("regular" as const),
        builds: n === "zip" ? all.filter((b) => !b.startsWith("php-7.4")) : all,
      })),
      ...["bz2", "ffi", "ftp", "gmp", "ldap", "soap", "sockets", "tidy"].map((n) => ({
        name: n,
        in_profile: false,
        kind: "regular" as const,
        builds: n === "tidy" ? all.slice(0, 2) : all,
      })),
    ],
    overrides: [
      {
        build: names[3]?.[0] ?? "",
        version: names[3]?.[1] ?? "",
        items: [
          { kind: "override-setting", key: "memory_limit", value: "512M", profile: "2048M" },
          { kind: "override-extension", name: "sockets", on: true },
        ],
      },
    ],
    issues: [],
    defaults: { short_open_tag: "Off", allow_url_fopen: "On", file_uploads: "On", max_file_uploads: "20", default_charset: "UTF-8", output_buffering: "4096", "session.cookie_lifetime": "0" },
    builds: builds.map((b) => ({ name: b.name, version: b.version, active: b.active })),
  };
}

function mockIssues(d: Draft): Issue[] {
  const out: Issue[] = [];
  for (const [k, v] of Object.entries(d.settings)) {
    if (!/^[A-Za-z_][A-Za-z0-9_.]*$/.test(k))
      out.push({ key: k, level: "error", code: "bad-key", message: "" });
    if (/^"?([A-Za-z]:[\\/]|\/)/.test(v))
      out.push({ key: k, level: "warning", code: "absolute-path", message: "" });
  }
  if (!/^(-1|\d+[KMG]?)$/i.test(d.settings.memory_limit ?? "1"))
    out.push({ key: "memory_limit", level: "error", code: "bad-value", message: "" });
  return out;
}

function savePlan(d: Draft): ProfileSave {
  const changed = d.settings.memory_limit !== savedDraft.settings.memory_limit;
  return {
    path: win(root, "etc", "php", "profile.json"),
    hunks: changed
      ? [
          {
            old_start: 48,
            new_start: 48,
            lines: [
              { kind: "same", text: '  "settings": {' },
              { kind: "removed", text: `    "memory_limit": "${savedDraft.settings.memory_limit}",` },
              { kind: "added", text: `    "memory_limit": "${d.settings.memory_limit}",` },
              { kind: "same", text: '    "upload_max_filesize": "2G",' },
            ],
          },
        ]
      : [],
    issues: mockIssues(d),
    changed: changed ? [{ kind: "setting", name: "memory_limit" }] : [],
    replaced: changed
      ? [{ build: names[3]?.[0] ?? "", item: { kind: "setting", name: "memory_limit" }, value: "512M" }]
      : [],
    overrides: [],
    pending_builds: changed ? snapshot().builds.map((b) => b.name) : [],
  };
}

function applyAllPlan(d: Draft): ApplyAllPlan {
  return {
    save: savePlan(d),
    builds: snapshot().builds.map((b) => ({
      ...iniEdit(b.name, { kind: "apply-profile" }),
      not_applied: [],
      dropped: [],
      dropped_extensions: [],
    })),
  };
}

let lastDraft: Draft | null = null;

export async function phpMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_build_details":
      return details(String(args?.name));
    case "get_extensions":
      await wait(150);
      return extensions(String(args?.name));
    case "plan_ini_edit":
      await wait(300);
      return iniEdit(String(args?.name), args?.action as { kind: string });
    case "apply_ini_edit":
      await wait(300);
      return {
        backup_dir: win(root, "data", "backup", "20261117-200000-apply-profile"),
        bak_file: win(root, "bin", "php", String(args?.name), "php.ini.bak-20261117-200000"),
        warnings: [],
      };
    case "get_profile":
      return profileView();
    case "check_profile_draft":
      return mockIssues(args?.draft as Draft);
    case "plan_profile_save":
      lastDraft = args?.draft as Draft;
      return savePlan(lastDraft);
    case "apply_profile_save":
      await wait(300);
      if (lastDraft) savedDraft = lastDraft;
      return { backup_dir: win(root, "data", "backup", "20261119-150000-profile") };
    case "plan_profile_apply_all":
      await wait(700);
      lastDraft = args?.draft as Draft;
      return applyAllPlan(lastDraft);
    case "plan_promote":
      await wait(500);
      lastDraft = { ...savedDraft, settings: { ...savedDraft.settings, memory_limit: "512M" } };
      return applyAllPlan(lastDraft);
    case "apply_profile_apply_all":
      await wait(800);
      if (lastDraft) savedDraft = lastDraft;
      return {
        backup_dir: win(root, "data", "backup", "20261119-150000-apply-all"),
        builds: snapshot().builds.map((b) => ({
          build: b.name,
          unchanged: false,
          outcome: { backup_dir: null, bak_file: null, warnings: [] },
          error: null,
        })),
      };
    case "plan_migration":
      await wait(200);
      return [];
    case "apply_migration":
      return null;
    default:
      return UNHANDLED;
  }
}
