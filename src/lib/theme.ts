import type { AccentMode } from "./api";

/** Brand color or Windows accent (`data-accent` on <html>; the app sets it
 * before the first paint, this keeps it in sync after a change). */
export function setAccentMode(mode: AccentMode) {
  document.documentElement.dataset.accent = mode;
}

/** "Tema" in Ajustes (phase 17): the one of Windows, light or dark. */
export type ThemeMode = "system" | "light" | "dark";

/** `data-theme` on <html> (tokens.css turns it into the `color-scheme`).
 * The app sets it before the first paint; in the browser mode, `?theme=`. */
export function setThemeMode(mode: ThemeMode) {
  document.documentElement.dataset.theme = mode;
}

if (import.meta.env.DEV && !document.documentElement.dataset.theme) {
  const q = new URLSearchParams(location.search).get("theme");
  setThemeMode(q === "light" || q === "dark" ? q : "system");
}
