// Web (phases 9, 10 and 13): the sites, Nginx, the CA and the certificates,
// the DNS and the shares.
import { call, on } from "../../lib/api";
import type { ServiceStatus } from "../dashboard/api";

/** `sites::SitePhp`. */
export type SitePhp = { line: string; major: number; minor: number; version: string; name: string; dir: string };

/** `sites::Problem`. */
export type SiteProblem =
  | { code: "root-missing" }
  | { code: "php-missing"; php: string }
  | { code: "domain-duplicate"; domain: string; other: string }
  | { code: "bad-name" };

export type Listen = { address: string; https: boolean; default: boolean };

/** `sites::Site`. */
export type Site = {
  name: string;
  kind: "auto" | "manual";
  folder: string;
  root: string;
  domains: string[];
  phpChoice: string;
  php: SitePhp | null;
  https: boolean;
  clientMaxBodySize: string | null;
  listen: Listen[];
  composerPhp: string | null;
  problems: SiteProblem[];
};

export type CaMeta = { name: string; notAfter: string; sha256: string };
export type CaState = { state: "missing" } | ({ state: "ready" } & CaMeta) | ({ state: "foreign" } & CaMeta);
export type CertState =
  | { state: "missing" }
  | { state: "ok"; not_after: string; days: number }
  | { state: "expiring"; not_after: string; days: number }
  | { state: "expired"; not_after: string }
  | { state: "names"; missing: string[] }
  | { state: "other-ca" };
export type SiteCert = { name: string; domains: string[] } & CertState;
export type SslStatus = { ca: CaState; trusted: boolean | null; sites: SiteCert[] };

export type HostsInfo = { path: string; block: boolean; names: string[]; missing: string[]; command: string };

export type WebSettings = {
  httpPort: number;
  httpsPort: number;
  phpPortBase: number;
  phpChildren: number;
  phpMaxRequests: number;
};

/** `src-tauri/src/web.rs::CaOutside` (phase 10). */
export type CaOutside = {
  bundle: "ok" | "missing" | "outdated" | "no-cacert";
  bundlePath: string;
  profileUsesBundle: boolean;
  profileCommand: string;
  nodeEnv: string | null;
  nodeWant: string;
};

/** A socket on the address of the DNS (`workbench_core::dns::Owner`). */
export type DnsOwner = {
  proto: "udp" | "tcp";
  port: number;
  addr: string;
  pid: number;
  name: string;
  exe: string | null;
  services: string[];
};

export type ZoneRule = { namespace: string; servers: string[]; ok: boolean };
export type NrptCheck = { policy: boolean; zones: ZoneRule[]; portOk: boolean };
export type DnsProbe = { name: string; addrs: string[]; error: string | null; ok: boolean };

/** `src-tauri/src/dns.rs::DnsView`. */
export type DnsView = (
  | { state: "off" }
  | { state: "running"; addr: string }
  | { state: "failed"; message: string }
) & {
  status: {
    enabled: boolean;
    address: string;
    invalid: string | null;
    responding: boolean;
    owners: DnsOwner[];
    nrpt: NrptCheck | null;
    windows: DnsProbe[];
    command: string;
  };
  ownPid: number;
  realRoot: boolean;
};

export type DnsNameTest = {
  name: string;
  inZone: boolean;
  workbench: string[];
  workbenchError: string | null;
  windows: DnsProbe;
};

/** `src-tauri/src/web.rs::WebView`. */
export type WebView = {
  sites: Site[];
  roots: string[];
  written: boolean;
  phpLines: { line: string; version: string }[];
  activePhp: string | null;
  nginxInstalled: boolean;
  nginxActive: string | null;
  configChanges: number;
  ssl: SslStatus;
  caOutside: CaOutside;
  hosts: HostsInfo;
  web: WebSettings;
  laragon: string | null;
  confDir: string;
  logsDir: string;
};

export type SiteEdit = {
  domains?: string[];
  php?: string;
  https?: boolean;
  maxBody?: string;
  localhost?: boolean;
  listen?: string;
  listenHttps?: boolean;
};

export type SiteChange =
  | { kind: "set"; name: string; edit: SiteEdit }
  | { kind: "add"; name: string; folder: string; edit: SiteEdit }
  | { kind: "remove"; name: string }
  | { kind: "hide"; name: string }
  | { kind: "show"; name: string }
  | { kind: "add-root"; dir: string }
  | { kind: "remove-root"; dir: string }
  | { kind: "import-laragon" };

export type NginxTest = { tested: boolean; ok: boolean; output: string };

export type ChangePlan = {
  sitesDiff: string;
  files: { path: string; kind: "added" | "changed" | "removed"; diff: string }[];
  withoutCert: string[];
  notes: string[];
  test: NginxTest;
};

export type Applied = { lines: string[] };

export type SiteCheck = {
  name: string;
  url: string;
  status: number | null;
  php: string | null;
  expectedPhp: string | null;
  ok: boolean;
  error: string | null;
};

export const getWeb = () => call<WebView>("get_web");
/** The favicons of the sites that have one (`data:` URLs), by name. */
export const getSiteIcons = () => call<Record<string, string>>("get_site_icons");
export const planSiteChange = (change: SiteChange) => call<ChangePlan>("plan_site_change", { change });
export const applySiteChange = () => call<Applied>("apply_site_change");
export const webReload = () => call<Applied>("web_reload");
export const testNginx = () => call<NginxTest>("test_nginx");
export const checkSites = () => call<SiteCheck[]>("check_sites");
export const sslInit = (replace: boolean) => call<Applied>("ssl_init", { replace });
export const sslTrust = (on: boolean) => call<boolean>("ssl_trust", { on });
export const sslRenew = (all: boolean) => call<Applied>("ssl_renew", { all });
export const openSite = (name: string) => call<void>("open_site", { name });
export const openSiteFolder = (name: string) => call<void>("open_site_folder", { name });
export const openSiteTerminal = (name: string) => call<void>("open_site_terminal", { name });
export const openNginxFile = (which: string) => call<void>("open_nginx_file", { which });
export const writeCaBundle = () => call<Applied>("write_ca_bundle");

export const getDns = () => call<DnsView>("get_dns");
export const setDnsEnabled = (on: boolean) => call<DnsView>("set_dns_enabled", { on });
export const testDnsName = (name: string) => call<DnsNameTest>("test_dns_name", { name });
/** The DNS of the tray started, stopped or failed. */
export const onDnsChanged = (cb: () => void) => on<null>("dns-changed", () => cb());

/** `share::Warning`: what may not work from outside (phase 13). */
export type ShareWarning = "app-debug" | "root-url" | "vite-hot" | "wordpress-home";

/** `share::ShareStatus`: a shared site and its tunnel. */
export type ShareStatus = {
  site: string;
  port: number;
  allowedMail?: string[];
  since: string;
  service: ServiceStatus;
  warnings: ShareWarning[];
};

export const getShares = () => call<ShareStatus[]>("get_shares");
export const startShare = (site: string, allowedMail: string[]) =>
  call<ShareStatus>("start_share", { site, allowedMail });
export const stopShare = (site: string) => call<boolean>("stop_share", { site });
export const openShare = (site: string) => call<void>("open_share", { site });
