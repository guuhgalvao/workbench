// The page shown and the way to open another one, for any component (the
// breadcrumb of the headers, the cards of a parent page, the search).

import { createContext, useContext } from "react";

import type { Page } from "./pages";

export type Navigation = {
  page: Page;
  /** Opens a page; with `section`, scrolls to the group with that title. */
  open: (page: Page, section?: string) => void;
};

export const NavigationContext = createContext<Navigation>({ page: "services", open: () => {} });

export const useNavigation = () => useContext(NavigationContext);

/** Scrolls the main area to the group (h2) whose title is `section`. */
export function scrollToSection(section: string) {
  const want = section.trim().toLowerCase();
  const h = [...document.querySelectorAll<HTMLElement>("main h2")].find(
    (e) => e.textContent?.trim().toLowerCase() === want,
  );
  if (!h) return false;
  h.scrollIntoView({ block: "start", behavior: "smooth" });
  h.classList.add("section-found");
  setTimeout(() => h.classList.remove("section-found"), 1600);
  return true;
}
