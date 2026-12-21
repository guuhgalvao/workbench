import { type ComponentType, lazy, startTransition, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import {
  type Accent,
  type AppSettings,
  getAccent,
  getAppSettings,
  getState,
  inTauri,
  onAccentChanged,
  onNavigate,
  onSettingsChanged,
  onStateChanged,
  showWindow,
  windowReady,
} from "./lib/api";
import { runDoctor } from "./features/doctor/api";
import { setAccentMode, setThemeMode } from "./lib/theme";
import { setLanguage, settingLanguage, useLanguage, useT } from "./lib/i18n";
import { isPage, type Page } from "./lib/pages";
import { NavigationContext, scrollToSection } from "./lib/navigation";
import { NavPane } from "./components/NavPane";
import { IconDefs } from "./components/icons/AppIcon";
import { DevBar } from "./components/DevBar";
import { LoadingState } from "./components/settings/LoadingState";
import { ServicesPage } from "./features/dashboard/ServicesPage";
import { FeatureOffBar } from "./features/settings/FeaturesGroup";

/** A page loaded on demand (`React.lazy`), with `preload` to load it ahead. */
function page<C extends ComponentType<any>>(load: () => Promise<C>) {
  let loading: Promise<{ default: C }> | undefined;
  const get = () => (loading ??= load().then((c) => ({ default: c })));
  return Object.assign(lazy(get), { preload: get });
}

// Phase 25: each page is loaded when it opens (the start page right away),
// but the dashboard, the start page of almost every opening: in the bundle,
// it draws with the first render. A change of page is a transition: the page
// before stays until the new one is loaded, so nothing flashes.
const CleanupPage = page(() => import("./features/cleanup/CleanupPage").then((m) => m.CleanupPage));
const DoctorPage = page(() => import("./features/doctor/DoctorPage").then((m) => m.DoctorPage));
const ComposerPage = page(() => import("./features/php/ComposerPage").then((m) => m.ComposerPage));
const GitPage = page(() => import("./features/git/GitPage").then((m) => m.GitPage));
const ClisPage = page(() => import("./features/clis/ClisPage").then((m) => m.ClisPage));
const ExtensionsPage = page(() => import("./features/php/ExtensionsPage").then((m) => m.ExtensionsPage));
const MailPage = page(() => import("./features/mail/MailPage").then((m) => m.MailPage));
const DomainsPage = page(() => import("./features/web/DomainsPage").then((m) => m.DomainsPage));
const NginxPage = page(() => import("./features/web/NginxPage").then((m) => m.NginxPage));
const SitesPage = page(() => import("./features/web/SitesPage").then((m) => m.SitesPage));
const NewProjectPage = page(() => import("./features/projects/NewProjectPage").then((m) => m.NewProjectPage));
const PythonPage = page(() => import("./features/python/PythonPage").then((m) => m.PythonPage));
const UvPage = page(() => import("./features/python/UvPage").then((m) => m.UvPage));
const JavaPage = page(() => import("./features/java/JavaPage").then((m) => m.JavaPage));
const ProjectsPage = page(() => import("./features/projects/ProjectsPage").then((m) => m.ProjectsPage));
const MysqlPage = page(() => import("./features/databases/MysqlPage").then((m) => m.MysqlPage));
const DatabasesPage = page(() => import("./features/databases/DatabasesPage").then((m) => m.DatabasesPage));
const PostgresPage = page(() => import("./features/databases/PostgresPage").then((m) => m.PostgresPage));
const SqlitePage = page(() => import("./features/databases/SqlitePage").then((m) => m.SqlitePage));
const NodePage = page(() => import("./features/node/NodePage").then((m) => m.NodePage));
const PhpPage = page(() => import("./features/php/PhpPage").then((m) => m.PhpPage));
const PnpmPage = page(() => import("./features/node/PnpmPage").then((m) => m.PnpmPage));
const YarnPage = page(() => import("./features/node/YarnPage").then((m) => m.YarnPage));
const BunPage = page(() => import("./features/node/RuntimePages").then((m) => m.BunPage));
const DenoPage = page(() => import("./features/node/RuntimePages").then((m) => m.DenoPage));
const ProfilePage = page(() => import("./features/php/ProfilePage").then((m) => m.ProfilePage));
const SettingsPage = page(() => import("./features/settings/SettingsPage").then((m) => m.SettingsPage));
const SetupPage = page(() => import("./features/setup/SetupPage").then((m) => m.SetupPage));

function applyAccent(a: Accent) {
  const s = document.documentElement.style;
  s.setProperty("--sys-accent", a.accent);
  s.setProperty("--sys-accent-dark1", a.dark1);
  s.setProperty("--sys-accent-dark2", a.dark2);
  s.setProperty("--sys-accent-dark3", a.dark3);
  s.setProperty("--sys-accent-light1", a.light1);
  s.setProperty("--sys-accent-light2", a.light2);
  s.setProperty("--sys-accent-light3", a.light3);
}


/** System accent color, live (accent-changed), the accent mode, and (phase
 * 17) the theme and the language when Ajustes changes them. */
function useAccent() {
  useEffect(() => {
    getAccent().then(applyAccent, () => {});
    if (!document.documentElement.dataset.accent) setAccentMode("brand");
    // The saved settings, also on opening: the app writes them before the
    // page runs (init script), but that script can miss the first load.
    const apply = (s: AppSettings) => {
      setAccentMode(s.accent);
      setThemeMode(s.theme ?? "system");
      void setLanguage(settingLanguage(s.language));
    };
    // In the browser mode, the URL and the bar choose them.
    getAppSettings().then((s) => (inTauri ? apply(s) : setAccentMode(s.accent)), () => {});
    const off = onAccentChanged(applyAccent);
    const offSettings = onSettingsChanged(apply);
    return () => {
      off.then((f) => f());
      offSettings.then((f) => f());
    };
  }, []);
}

/** Changes made in the tray, by `wb` or by another tool. */
function useStateEvents() {
  const qc = useQueryClient();
  useEffect(() => {
    const off = onStateChanged(() => {
      qc.invalidateQueries({ queryKey: ["state"] });
      qc.invalidateQueries({ queryKey: ["doctor"] });
      qc.invalidateQueries({ queryKey: ["build-details"] });
      qc.invalidateQueries({ queryKey: ["catalog"] });
      qc.invalidateQueries({ queryKey: ["tool-catalog"] });
      qc.invalidateQueries({ queryKey: ["extensions"] });
      qc.invalidateQueries({ queryKey: ["profile"] });
      qc.invalidateQueries({ queryKey: ["migration"] });
      qc.invalidateQueries({ queryKey: ["services"] });
      qc.invalidateQueries({ queryKey: ["mysql-info"] });
      qc.invalidateQueries({ queryKey: ["mail-info"] });
      // Phase 25: an install turns its area on.
      qc.invalidateQueries({ queryKey: ["features"] });
    });
    return () => {
      off.then((f) => f());
    };
  }, [qc]);
}

if (!inTauri) document.documentElement.classList.add("no-mica");

function startPage(): Page | "setup" {
  const fromUrl = import.meta.env.DEV ? new URLSearchParams(location.search).get("page") : null;
  const p = fromUrl ?? (window as unknown as { __WB_START_PAGE?: string }).__WB_START_PAGE;
  if (p === "setup" || (import.meta.env.DEV && p?.startsWith("setup-"))) return "setup";
  return isPage(p) ? p : "services";
}

const PAGES: Record<Page | "setup", { preload: () => Promise<unknown> }> = {
  php: PhpPage,
  extensions: ExtensionsPage,
  node: NodePage,
  pnpm: PnpmPage,
  yarn: YarnPage,
  bun: BunPage,
  deno: DenoPage,
  python: PythonPage,
  uv: UvPage,
  java: JavaPage,
  composer: ComposerPage,
  git: GitPage,
  clis: ClisPage,
  services: { preload: () => Promise.resolve() },
  databases: DatabasesPage,
  mysql: MysqlPage,
  postgresql: PostgresPage,
  sqlite: SqlitePage,
  mail: MailPage,
  sites: SitesPage,
  projects: ProjectsPage,
  "new-project": NewProjectPage,
  domains: DomainsPage,
  nginx: NginxPage,
  profile: ProfilePage,
  doctor: DoctorPage,
  cleanup: CleanupPage,
  settings: SettingsPage,
  setup: SetupPage,
};

// The first page loads while the state is read; the window shows with both.
const first = startPage();
const firstLoaded = PAGES[first].preload().catch(() => {});

export default function App() {
  // "setup" is the assistant of a new root (phase 23): the whole window, not
  // one of the pages of the pane.
  const [page, setPageNow] = useState<Page | "setup">(first);
  const setPage = useCallback((p: Page | "setup") => startTransition(() => setPageNow(p)), []);
  const [firstReady, setFirstReady] = useState(false);
  useEffect(() => {
    void firstLoaded.then(() => setFirstReady(true));
  }, []);
  // A new language renders the screens again from the start (their texts
  // are read at render).
  const lang = useLanguage();
  const t = useT();
  useAccent();
  useStateEvents();

  // "Perfil do PHP…" in the tray with the window open.
  useEffect(() => {
    const off = onNavigate((p) => {
      if (p === "setup" || isPage(p)) setPage(p);
    });
    return () => {
      off.then((f) => f());
    };
  }, [setPage]);

  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const doctor = useQuery({ queryKey: ["doctor"], queryFn: runDoctor });
  const doctorErrors = doctor.data?.filter((c) => c.state === "error").length ?? 0;

  // The window is created hidden: shown with the first screen with data
  // (or the error), so its empty transparent frame never shows. Also the
  // opening time, from "Abrir" in the tray to that screen. A hidden page may
  // get no animation frame: the timeout covers it.
  const reported = useRef(false);
  useEffect(() => {
    if (state.isPending || !firstReady || reported.current) return;
    reported.current = true;
    let done = false;
    const fire = () => {
      if (done) return;
      done = true;
      showWindow().catch(() => {});
      if (state.isSuccess) windowReady().catch(() => {});
    };
    requestAnimationFrame(fire);
    setTimeout(fire, 50);
  }, [state.isPending, state.isSuccess, firstReady]);

  // Opening a page from the search (or a card) with a section: scrolls to it
  // once the page is drawn (a page that loads its data may draw it later).
  const open = useCallback((p: Page, section?: string) => {
    setPage(p);
    if (!section) return;
    let tries = 0;
    const seek = () => {
      if (scrollToSection(section) || ++tries > 10) return;
      setTimeout(seek, 150);
    };
    setTimeout(seek, 50);
  }, [setPage]);
  const navigation = useMemo(() => ({ page: page === "setup" ? ("services" as const) : page, open }), [page, open]);

  if (page === "setup")
    return (
      <NavigationContext.Provider value={{ page: "services", open }}>
        <div className="flex h-full" key={lang}>
          <IconDefs />
          <Suspense fallback={<LoadingState />}>
            <SetupPage onClose={() => setPage("services")} />
          </Suspense>
        </div>
      </NavigationContext.Provider>
    );

  return (
    <NavigationContext.Provider value={navigation}>
    <div className="flex h-full">
      <IconDefs />
      <a href="#content" className="skip-link">
        {t("common.nav.skip")}
      </a>
      <NavPane page={page} onSelect={setPage} onOpen={open} doctorErrors={doctorErrors} />
      <main
        id="content"
        tabIndex={-1}
        className="scroll min-w-0 flex-1 rounded-ss-overlay border-t border-s border-layer-stroke bg-layer outline-none"
      >
        <div key={lang} className="page-frame mx-auto max-w-[1000px]">
          <FeatureOffBar page={page} />
          <Suspense fallback={<LoadingState />}>
          {page === "php" && <PhpPage onShowDoctor={() => setPage("doctor")} />}
          {page === "extensions" && <ExtensionsPage onShowProfile={() => setPage("profile")} />}
          {page === "node" && <NodePage onShowDoctor={() => setPage("doctor")} />}
          {page === "pnpm" && <PnpmPage onShowDoctor={() => setPage("doctor")} />}
          {page === "yarn" && <YarnPage onShowDoctor={() => setPage("doctor")} />}
          {page === "bun" && <BunPage onShowDoctor={() => setPage("doctor")} />}
          {page === "deno" && <DenoPage onShowDoctor={() => setPage("doctor")} />}
          {page === "python" && <PythonPage onShowDoctor={() => setPage("doctor")} />}
          {page === "uv" && <UvPage onShowDoctor={() => setPage("doctor")} />}
          {page === "java" && <JavaPage onShowDoctor={() => setPage("doctor")} />}
          {page === "composer" && <ComposerPage onShowDoctor={() => setPage("doctor")} />}
          {page === "git" && <GitPage onShowDoctor={() => setPage("doctor")} />}
          {page === "clis" && <ClisPage onShowDoctor={() => setPage("doctor")} />}
          {page === "services" && <ServicesPage onOpen={setPage} />}
          {page === "databases" && <DatabasesPage onOpen={setPage} />}
          {page === "mysql" && <MysqlPage onShowDoctor={() => setPage("doctor")} />}
          {page === "postgresql" && <PostgresPage onShowDoctor={() => setPage("doctor")} />}
          {page === "sqlite" && <SqlitePage onShowDoctor={() => setPage("doctor")} />}
          {page === "mail" && <MailPage onShowProfile={() => setPage("profile")} />}
          {page === "sites" && (
            <SitesPage onOpenDomains={() => setPage("domains")} onNewProject={() => setPage("new-project")} />
          )}
          {page === "projects" && <ProjectsPage onOpen={setPage} />}
          {page === "new-project" && <NewProjectPage onOpen={setPage} />}
          {page === "domains" && <DomainsPage />}
          {page === "nginx" && <NginxPage />}
          {page === "profile" && <ProfilePage />}
          {page === "doctor" && <DoctorPage />}
          {page === "cleanup" && <CleanupPage onOpen={setPage} />}
          {page === "settings" && <SettingsPage />}
          </Suspense>
        </div>
      </main>
      {!inTauri && import.meta.env.DEV && <DevBar page={page} onSelect={setPage} />}
    </div>
    </NavigationContext.Provider>
  );
}
