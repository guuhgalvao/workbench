// The sheet of the colored icons (phase 17), only in the browser mode:
// http://localhost:1420/?sheet=icons&theme=light|dark. Each icon at the
// sizes of the app, on the surfaces where it appears, beside the glyph it
// replaces. A tool for reviewing the drawings; it never reaches the app.

import { AppIcon, IconDefs, ICON_NAMES, type IconName } from "../components/icons/AppIcon";
import { FluentIcon, G } from "../components/FluentIcon";
import { setThemeMode, type ThemeMode } from "../lib/theme";

/** The glyph each icon replaces (none for the new group icons). */
const BEFORE: Partial<Record<IconName, string>> = {
  projects: G.folder,
  "new-project": G.add,
  php: G.code,
  extensions: G.apps,
  profile: G.sliders,
  node: G.library,
  pnpm: G.package,
  python: G.devTools,
  uv: G.package,
  composer: G.package,
  git: G.devTools,
  databases: G.disk,
  mysql: G.server,
  postgresql: G.server,
  mail: G.mail,
  sites: G.globe,
  domains: G.lock,
  nginx: G.network,
  doctor: G.health,
  cleanup: G.broom,
  settings: G.settings,
};

const SIZES = [16, 20, 24, 32];

function Row({ name }: { name: IconName }) {
  const before = BEFORE[name];
  return (
    <tr className="border-t border-divider">
      <td className="py-2 pe-4 font-mono text-caption">{name}</td>
      <td className="pe-4 text-fg-2">{before ? <FluentIcon glyph={before} size={16} /> : "—"}</td>
      {SIZES.map((s) => (
        <td key={s} className="pe-4">
          <AppIcon name={name} size={s} />
        </td>
      ))}
      <td className="pe-4">
        <span className="inline-flex rounded-control border border-card-stroke bg-card p-2">
          <AppIcon name={name} size={20} />
        </span>
      </td>
      <td>
        <AppIcon name={name} size={64} />
      </td>
    </tr>
  );
}

/** The pane as it will look: 16 px icons beside their labels. */
function Pane() {
  const items: [IconName, string, boolean?][] = [
    ["dashboard", "Painel"],
    ["projects", "Projetos"],
    ["languages", "Linguagens", true],
    ["php", "PHP"],
    ["node", "Node"],
    ["python", "Python"],
    ["services-group", "Serviços", true],
    ["databases", "Bancos"],
    ["mail", "E-mail"],
    ["web", "Web", true],
    ["sites", "Sites"],
    ["domains", "Domínios e HTTPS"],
    ["nginx", "Nginx"],
    ["doctor", "Diagnóstico"],
    ["cleanup", "Limpeza"],
    ["settings", "Ajustes"],
  ];
  return (
    <div className="w-[280px] rounded-overlay border border-card-stroke py-2">
      {items.map(([n, label, group]) => (
        <div key={n} className={`flex h-9 items-center gap-4 px-4 text-body ${group ? "" : "ps-10"}`}>
          <AppIcon name={n} size={16} />
          <span className="flex-1">{label}</span>
          {group && <FluentIcon glyph={G.chevronDown} size={12} className="text-fg-2" />}
        </div>
      ))}
    </div>
  );
}

export function IconSheet() {
  const theme = (new URLSearchParams(location.search).get("theme") ?? "system") as ThemeMode;
  setThemeMode(theme);
  return (
    <main className="scroll h-full overflow-auto p-8 text-fg-1">
      <IconDefs />
      <h1 className="mb-6 text-subtitle">Icons — {theme}</h1>
      <div className="flex items-start gap-10">
        <table className="text-body">
          <thead>
            <tr className="text-start text-caption text-fg-2">
              <th className="pe-4 text-start font-normal">name</th>
              <th className="pe-4 text-start font-normal">before</th>
              {SIZES.map((s) => (
                <th key={s} className="pe-4 text-start font-normal">
                  {s}
                </th>
              ))}
              <th className="pe-4 text-start font-normal">card</th>
              <th className="text-start font-normal">64</th>
            </tr>
          </thead>
          <tbody>
            {ICON_NAMES.map((n) => (
              <Row key={n} name={n} />
            ))}
          </tbody>
        </table>
        <Pane />
      </div>
      <div className="mt-10 grid grid-cols-6 gap-6">
        {ICON_NAMES.map((n) => (
          <figure key={n} className="flex flex-col items-center gap-2">
            <AppIcon name={n} size={96} />
            <figcaption className="font-mono text-caption text-fg-2">{n}</figcaption>
          </figure>
        ))}
      </div>
    </main>
  );
}
