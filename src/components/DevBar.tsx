// The small bar of the browser mode (`npm run dev`, outside Tauri): the
// language, the theme and the page, as `?lang=`, `?theme=` and `?page=`
// do at the start. Never in the app.

import { useEffect, useState } from "react";

import { LANGUAGES, nativeName, setLanguage, useLanguage, useT } from "../lib/i18n";
import { setThemeMode, type ThemeMode } from "../lib/theme";
import { PAGES, type Page } from "./NavPane";

const THEMES: ThemeMode[] = ["system", "light", "dark"];

export function DevBar({ page, onSelect }: { page: Page; onSelect: (p: Page) => void }) {
  const t = useT();
  const lang = useLanguage();
  const read = () => (document.documentElement.dataset.theme as ThemeMode | undefined) ?? "system";
  const [theme, setTheme] = useState(read);
  // Follows a change made in Ajustes too.
  useEffect(() => {
    const o = new MutationObserver(() => setTheme(read()));
    o.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
    return () => o.disconnect();
  }, []);
  const themeLabel = { system: t("common.devBar.themeSystem"), light: t("common.devBar.themeLight"), dark: t("common.devBar.themeDark") };
  const select = "rounded-control border border-control-stroke bg-control px-1 py-0.5 text-caption text-fg-1";
  return (
    <div
      role="toolbar"
      data-devbar
      aria-label={t("common.devBar.label")}
      className="fixed end-3 bottom-3 z-50 flex items-center gap-2 rounded-overlay border border-card-stroke bg-dialog px-2 py-1.5 text-caption text-fg-2 shadow-lg"
    >
      <span className="font-semibold">{t("common.devBar.label")}</span>
      <label className="flex items-center gap-1">
        {t("common.devBar.language")}
        <select className={select} value={lang} onChange={(e) => void setLanguage(e.target.value)}>
          {LANGUAGES.map((l) => (
            <option key={l} value={l}>
              {nativeName(l)}
            </option>
          ))}
        </select>
      </label>
      <label className="flex items-center gap-1">
        {t("common.devBar.theme")}
        <select
          className={select}
          value={theme}
          onChange={(e) => setThemeMode(e.target.value as ThemeMode)}
        >
          {THEMES.map((th) => (
            <option key={th} value={th}>
              {themeLabel[th]}
            </option>
          ))}
        </select>
      </label>
      <label className="flex items-center gap-1">
        {t("common.devBar.page")}
        <select className={select} value={page} onChange={(e) => onSelect(e.target.value as Page)}>
          {PAGES.map((p) => (
            <option key={p} value={p}>
              {p}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}
