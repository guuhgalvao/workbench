// Sample data for `npm run dev`: the Sites, Nginx and Domínios e HTTPS screens
// and the sharing (phases 9, 10 and 13). Loaded by lib/mock.ts, only in a plain
// browser.
import {
  laragonWww,
  mockSites,
  phpOf,
  root,
  sitesView,
  UNHANDLED,
  wait,
  emptyRoot,
} from "../../lib/mock";
import type { ChangePlan, DnsOwner, DnsView, ShareStatus, SiteChange, WebView } from "./api";

// Phase 13: the shared sites (the browser mode starts with one).
export const mockShares: ShareStatus[] = [
  {
    site: "acme-shop",
    port: 8900,
    since: "2026-12-01T14:05:12",
    warnings: ["app-debug"],
    service: {
      key: "share-acme-shop",
      label: "Tunnel acme-shop",
      pid: 30_112,
      ports: [],
      since: "2026-12-01T14:05:12",
      uptimeSecs: 420,
      restarts: 0,
      conflicts: [],
      log: `${root}\\data\\logs\\share-acme-shop.log`,
      found: "https://gentle-orange-paper-lakes.trycloudflare.com",
      state: "running",
    },
  },
];

let caReady = true;
let caTrusted = false;

function webView(): WebView {
  const list = sitesView();
  return {
    sites: list,
    roots: [`${root}\\www`.replace(/\\/g, "/"), laragonWww.replace(/\\/g, "/")],
    written: true,
    phpLines: ["7.4", "8.0", "8.2", "8.3", "8.4", "8.5"].map((l) => ({ line: l, version: phpOf(l).version })),
    activePhp: "8.4.27",
    nginxInstalled: true,
    nginxActive: "1.30.8",
    configChanges: 0,
    ssl: {
      ca: caReady
        ? { state: "ready", name: "Workbench Local CA (2026-11-25)", notAfter: "2036-11-25", sha256: "ab12" }
        : { state: "missing" },
      trusted: caReady ? caTrusted : null,
      sites: list.map((s) => ({ name: s.name, domains: s.domains, state: "ok", not_after: "2029-02-28", days: 825 })),
    },
    caOutside: {
      bundle: "ok",
      bundlePath: `${root}\\etc\\ssl\\cacert-workbench.pem`,
      profileUsesBundle: false,
      profileCommand: "wb php profile ca-bundle on --all",
      nodeEnv: null,
      nodeWant: `${root}\\etc\\ssl\\ca\\workbench-ca.crt`,
    },
    hosts: {
      path: "C:\\Windows\\System32\\drivers\\etc\\hosts",
      block: false,
      names: list.map((s) => `${s.name}.test`),
      missing: ["store_exporter.test"],
      command: "wb admin run hosts --apply",
    },
    web: { httpPort: 80, httpsPort: 443, phpPortBase: 9000, phpChildren: 4, phpMaxRequests: 500 },
    laragon: "C:\\laragon",
    confDir: `${root}\\etc\\nginx`,
    logsDir: `${root}\\data\\logs\\nginx`,
  };
}

let dnsOn = true;

function dnsView(): DnsView {
  const owners: DnsOwner[] = [
    { proto: "udp", port: 53, addr: "0.0.0.0:53", pid: 5576, name: "process", exe: null, services: ["SharedAccess"] },
  ];
  if (dnsOn) {
    for (const proto of ["udp", "tcp"] as const) {
      owners.push({
        proto,
        port: 53,
        addr: "127.0.0.53:53",
        pid: 4242,
        name: "Workbench.exe",
        exe: `${root}\\Workbench.exe`,
        services: [],
      });
    }
  }
  const status = {
    enabled: dnsOn,
    address: "127.0.0.53:53",
    invalid: null,
    responding: dnsOn,
    owners,
    nrpt: {
      policy: false,
      portOk: true,
      zones: [
        { namespace: ".test", servers: [], ok: false },
        { namespace: ".localhost", servers: [], ok: false },
      ],
    },
    windows: [
      { name: "wb-check.test", addrs: [], error: "Este host não é conhecido. (os error 11001)", ok: false },
      { name: "wb-check.localhost", addrs: [], error: "Este host não é conhecido. (os error 11001)", ok: false },
    ],
    command: "wb admin run dns-rule --apply",
  };
  const base = { status, ownPid: 4242, realRoot: true };
  return dnsOn ? { state: "running", addr: "127.0.0.53:53", ...base } : { state: "off", ...base };
}

let pendingChange: SiteChange | null = null;

function changePlan(change: SiteChange): ChangePlan {
  const name = "name" in change ? change.name : "";
  const diff =
    change.kind === "set" && change.edit.php
      ? `@@ -8,3 +8,4 @@\n   "sites": {\n+    "${name}": { "php": "${change.edit.php}" },\n     "clinic-reports-system": { "php": "8.5" },\n`
      : `@@ -1,3 +1,3 @@\n-  (antes)\n+  (depois)\n`;
  return {
    sitesDiff: diff,
    files: name ? [{ path: `sites/${name}.conf`, kind: "changed", diff: "-    fastcgi_pass 127.0.0.1:9084;\n+    fastcgi_pass 127.0.0.1:9085;\n" }] : [],
    withoutCert: [],
    notes: change.kind === "import-laragon" ? ["root added: C:/laragon/www", "clinic-reports-system: PHP 8.5 (composer.json asks for ^8.5)"] : [],
    test: { tested: true, ok: true, output: "nginx: the configuration file C:/workbench/tmp/nginx/next/nginx.conf syntax is ok\nnginx: configuration file C:/workbench/tmp/nginx/next/nginx.conf test is successful" },
  };
}

export async function webMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_web":
      await wait(150);
      return emptyRoot
        ? { ...webView(), roots: [`${root}\\www`], phpLines: [], activePhp: null, nginxInstalled: false, nginxActive: null, ssl: { ca: { state: "missing" }, trusted: null, sites: [] }, hosts: { ...webView().hosts, names: [], missing: [] }, laragon: null }
        : webView();
    case "get_shares":
      await wait(80);
      return emptyRoot ? [] : mockShares;
    case "start_share": {
      await wait(1500);
      const site = String(args?.site);
      const words = ["quiet-river-blue-lamp", "seven-fox-paper-hill", "north-cloud-amber-gate"];
      const s: ShareStatus = {
        site,
        port: 8900 + mockShares.length,
        allowedMail: (args?.allowedMail as string[]) ?? [],
        since: "2026-12-01T14:20:00",
        warnings: [],
        service: {
          ...mockShares[0].service,
          key: `share-${site}`,
          label: `Tunnel ${site}`,
          uptimeSecs: 0,
          found: `https://${words[mockShares.length % words.length]}.trycloudflare.com`,
        },
      };
      mockShares.push(s);
      return s;
    }
    case "stop_share": {
      await wait(400);
      const i = mockShares.findIndex((s) => s.site === args?.site);
      if (i >= 0) mockShares.splice(i, 1);
      return i >= 0;
    }
    case "open_share":
      return null;
    case "get_site_icons": {
      // Two sites with a favicon (SVG), one with a broken file (falls back).
      const svg = (fill: string, text: string) =>
        "data:image/svg+xml;base64," +
        btoa(
          `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="${fill}"/><text x="16" y="22" font-size="17" font-family="Segoe UI" font-weight="700" fill="#fff" text-anchor="middle">${text}</text></svg>`,
        );
      return {
        "acme-shop": svg("#2563eb", "A"),
        "health-cms": svg("#16a34a", "B"),
        ledger: "data:image/png;base64,bm90IGEgcG5n",
      };
    }
    case "plan_site_change":
      await wait(400);
      pendingChange = args?.change as SiteChange;
      return changePlan(pendingChange);
    case "apply_site_change": {
      await wait(700);
      const c = pendingChange;
      pendingChange = null;
      if (c?.kind === "set" && c.edit.php) {
        const s = mockSites.find((x) => x.name === c.name);
        if (s) s.php = c.edit.php;
      }
      if (c?.kind === "set" && c.edit.https !== undefined) {
        const s = mockSites.find((x) => x.name === c.name);
        if (s) s.https = c.edit.https;
      }
      return { lines: ["Iniciados: php-8.5", "O Nginx recarregou a configuração, sem parar."] };
    }
    case "web_reload":
      await wait(500);
      return { lines: ["Configuração aplicada (nginx -t: ok).", "O Nginx recarregou a configuração."] };
    case "test_nginx":
      await wait(400);
      return changePlan({ kind: "import-laragon" }).test;
    case "check_sites":
      await wait(900);
      return sitesView().map((s) => ({
        name: s.name,
        url: `https://${s.domains[0]}/`,
        status: s.name === "ledger" ? 500 : 200,
        php: s.name.startsWith("portfolio") ? null : s.php?.version ?? null,
        expectedPhp: s.php?.version ?? null,
        ok: true,
        error: null,
      }));
    case "ssl_init":
      await wait(600);
      caReady = true;
      return { lines: ["CA criada: Workbench Local CA (2026-11-25) (até 2036-11-25)."] };
    case "ssl_trust":
      await wait(600);
      caTrusted = Boolean(args?.on);
      return true;
    case "ssl_renew":
      await wait(500);
      return { lines: ["Todos os certificados estão em dia."] };
    case "write_ca_bundle":
      await wait(200);
      return { lines: ["O bundle do PHP já estava em dia."] };
    case "get_dns":
      await wait(150);
      return dnsView();
    case "set_dns_enabled":
      await wait(300);
      dnsOn = Boolean(args?.on);
      return dnsView();
    case "test_dns_name": {
      await wait(200);
      const name = String(args?.name ?? "").toLowerCase().replace(/\.$/, "");
      const local = /(^|\.)(test|localhost)$/.test(name);
      return {
        name,
        inZone: local,
        workbench: local && dnsOn ? ["127.0.0.1", "::1"] : [],
        workbenchError: local ? (dnsOn ? null : "nothing is listening on 127.0.0.53:53") : "REFUSED",
        windows: local
          ? { name, addrs: [], error: "Este host não é conhecido. (os error 11001)", ok: false }
          : { name, addrs: ["203.0.113.7"], error: null, ok: false },
      };
    }
    case "open_site":
    case "open_site_folder":
    case "open_site_terminal":
    case "open_nginx_file":
      return null;
    default:
      return UNHANDLED;
  }
}
