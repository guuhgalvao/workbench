import { useEffect, useMemo, useRef, useState } from "react";

import { useT, type T } from "../lib/i18n";
import { useRoot } from "../lib/root";
import { PagesOn, useFeatures, usePagesOn } from "../lib/features";
import {
  childrenOf as allChildrenOf,
  descriptionKey,
  FOLDING,
  keywordsKey,
  navPageOf,
  PAGE,
  PAGE_LIST,
  titleKey,
  type Group,
  type Page,
  type PageInfo,
} from "../lib/pages";
import { cn } from "../lib/utils";
import { FluentIcon, G } from "./FluentIcon";
import { AppIcon } from "./icons/AppIcon";

export { PAGES, type Page } from "../lib/pages";

const SYSTEM = { id: "system" as const, title: "common.groups.system" as const };

/** The subpages the pane lists: the ones of an area that is off are left out
 *  (phase 25). */
function useChildren() {
  const on = usePagesOn();
  return (id: Page) => allChildrenOf(id).filter((c) => on(c.id));
}

function NavItem({
  item,
  selected,
  badge,
  indent,
  sub,
  flat,
  withChevron,
  onSelect,
  onLeft,
  onRight,
}: {
  item: PageInfo;
  selected: boolean;
  badge?: number;
  /** Inside an open group of the accordion. */
  indent?: boolean;
  /** A subpage, one level below its page (revision 0.17.x). */
  sub?: boolean;
  /** The page is not inside a folding group (the top of the pane): its
   *  subpages are indented from the edge of the pane. */
  flat?: boolean;
  /** Room at the end for the chevron of a page with subpages. */
  withChevron?: boolean;
  onSelect: (p: Page) => void;
  /** Left arrow: back to the header of the group (or to the page above). */
  onLeft?: () => void;
  /** Right arrow on a page with subpages: opens it. */
  onRight?: () => void;
}) {
  const t = useT();
  const label = t(titleKey(item.id));
  return (
    <button
      type="button"
      data-page={item.id}
      aria-current={selected ? "page" : undefined}
      title={label}
      onClick={() => onSelect(item.id)}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft" && onLeft) {
          e.preventDefault();
          onLeft();
        } else if (e.key === "ArrowRight" && onRight) {
          e.preventDefault();
          onRight();
        }
      }}
      className={cn(
        "relative mx-1 flex h-9 shrink-0 items-center gap-3.5 rounded-control px-3 text-start text-body transition-colors duration-150",
        (indent || sub) && "nav-indent",
        indent && !sub && "ps-10",
        sub && (flat ? "ps-10" : "ps-[3.75rem]"),
        withChevron && "pe-9",
        selected ? "bg-subtle-hover" : "hover:bg-subtle-hover active:bg-subtle-pressed",
      )}
    >
      {selected && <Selection />}
      <AppIcon name={item.icon} size={20} />
      <span className="nav-label min-w-0 flex-1 truncate">{label}</span>
      {!!badge && (
        <span
          aria-label={t("common.nav.errors", { count: badge })}
          className="nav-badge flex h-4 min-w-4 items-center justify-center rounded-full bg-critical px-1 text-[11px] leading-none font-semibold text-dialog"
        >
          {badge}
        </span>
      )}
    </button>
  );
}

/** The bar of the WinUI selection, at the start of the item. */
const Selection = () => (
  <span className="nav-selected absolute start-0 top-1/2 h-4 w-[3px] -translate-y-1/2 rounded-full bg-accent" />
);

/** A plain list of pages (the top and System), with an optional title. */
function NavGroup({
  title,
  items,
  current,
  onSelect,
  doctorErrors,
  first,
}: {
  title?: string;
  items: PageInfo[];
  current: Page;
  onSelect: (p: Page) => void;
  doctorErrors: number;
  first?: boolean;
}) {
  const childrenOf = useChildren();
  if (items.length === 0) return null;
  return (
    <div className="flex flex-col gap-1" role="group" aria-label={title}>
      {title && (
        <div className={cn("nav-label px-4 pb-0.5 text-caption text-fg-2", first ? "pt-1" : "pt-3")}>{title}</div>
      )}
      {title && !first && <div className="nav-group-divider mx-3 my-1 h-px bg-divider" />}
      {items.map((i) =>
        childrenOf(i.id).length > 0 ? (
          <NavBranch key={i.id} item={i} current={current} onSelect={onSelect} onLeft={() => {}} flat />
        ) : (
          <NavItem
            key={i.id}
            item={i}
            selected={i.id === current}
            badge={i.id === "doctor" ? doctorErrors : undefined}
            onSelect={onSelect}
          />
        ),
      )}
    </div>
  );
}

/** A page of a group and, when it has subpages (PHP › Extensões, Bancos ›
 *  MySQL…), the subpages right below it, as in the NavigationView of
 *  Windows 11. The page has its own chevron; it opens by itself when it or
 *  a subpage is the current one, and is marked only while folded. */
function NavBranch({
  item,
  current,
  onSelect,
  onLeft,
  flat,
}: {
  item: PageInfo;
  current: Page;
  onSelect: (p: Page) => void;
  onLeft: () => void;
  /** At the top of the pane, not inside a folding group. */
  flat?: boolean;
}) {
  const t = useT();
  const childrenOf = useChildren();
  const kids = childrenOf(item.id);
  const within = item.id === current || kids.some((k) => k.id === current);
  const [open, setOpen] = useState(within);
  useEffect(() => {
    if (within) setOpen(true);
  }, [within]);
  const id = `nav-sub-${item.id}`;
  if (kids.length === 0) {
    return <NavItem item={item} selected={item.id === current} indent={!flat} onSelect={onSelect} onLeft={onLeft} />;
  }
  return (
    <div className="flex flex-col gap-1">
      <div className="relative">
        <NavItem
          item={item}
          selected={item.id === current || (!open && within)}
          indent={!flat}
          withChevron
          onSelect={onSelect}
          onLeft={onLeft}
          onRight={() => {
            if (!open) setOpen(true);
            else document.getElementById(id)?.querySelector<HTMLButtonElement>("button")?.focus();
          }}
        />
        <button
          type="button"
          tabIndex={-1}
          aria-expanded={open}
          aria-controls={id}
          aria-label={t("common.actions.expand")}
          onClick={() => setOpen(!open)}
          className="nav-label absolute end-3 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-control hover:bg-subtle-pressed"
        >
          <FluentIcon
            glyph={G.chevronDown}
            size={12}
            className={cn("text-fg-2 transition-transform duration-150", open && "rotate-180")}
          />
        </button>
      </div>
      <div
        id={id}
        role="group"
        aria-label={t(titleKey(item.id))}
        className={cn("grid transition-[grid-template-rows] duration-150", open ? "grid-rows-[1fr]" : "grid-rows-[0fr]")}
        inert={!open}
      >
        <div className="flex min-h-0 flex-col gap-1 overflow-hidden">
          {kids.map((k) => (
            <NavItem
              key={k.id}
              item={k}
              selected={k.id === current}
              sub
              flat={flat}
              onSelect={onSelect}
              onLeft={() => document.querySelector<HTMLButtonElement>(`[data-page="${item.id}"]`)?.focus()}
            />
          ))}
        </div>
      </div>
    </div>
  );
}

/** Narrow window: the pane shows only icons, so a group opens a flyout. */
function useNarrow() {
  const query = "(max-width: 759px)";
  const [narrow, setNarrow] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const m = window.matchMedia(query);
    const on = () => setNarrow(m.matches);
    m.addEventListener("change", on);
    return () => m.removeEventListener("change", on);
  }, []);
  return narrow;
}

/** A group of the accordion (as in PowerToys): the header opens and folds
 *  it; with the pane narrow, it opens a flyout with its pages instead. */
function FoldingGroup({
  group,
  items,
  current,
  open,
  narrow,
  onToggle,
  onSelect,
}: {
  group: (typeof FOLDING)[number];
  items: PageInfo[];
  current: Page;
  open: boolean;
  narrow: boolean;
  onToggle: (open: boolean) => void;
  onSelect: (p: Page) => void;
}) {
  const t = useT();
  const childrenOf = useChildren();
  const header = useRef<HTMLButtonElement>(null);
  const flyout = useRef<HTMLDivElement>(null);
  const [fly, setFly] = useState<{ top: number; left: number } | null>(null);
  const id = `nav-group-${group.id}`;
  const label = t(group.title);
  const inside = items.some((i) => i.id === current || childrenOf(i.id).some((c) => c.id === current));
  // The flyout lists the subpages right below their page.
  const flat = items.flatMap((i) => [i, ...childrenOf(i.id)]);

  // The flyout closes on a click outside it, on Escape and when the pane widens.
  useEffect(() => {
    if (!fly) return;
    const down = (e: MouseEvent) => {
      const target = e.target as Node;
      if (!flyout.current?.contains(target) && !header.current?.contains(target)) setFly(null);
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, [fly]);
  useEffect(() => {
    if (!narrow) setFly(null);
  }, [narrow]);
  useEffect(() => {
    if (fly) flyout.current?.querySelector<HTMLButtonElement>("button")?.focus();
  }, [fly]);

  const toggle = () => {
    if (narrow) {
      const r = header.current!.getBoundingClientRect();
      setFly(fly ? null : { top: r.top, left: r.right + 4 });
    } else {
      onToggle(!open);
    }
  };
  const expanded = narrow ? fly !== null : open;
  return (
    <div className="flex flex-col gap-1">
      <button
        ref={header}
        type="button"
        title={label}
        aria-expanded={expanded}
        aria-controls={narrow ? `${id}-flyout` : id}
        onClick={toggle}
        onKeyDown={(e) => {
          if (narrow) return;
          if (e.key === "ArrowRight") {
            e.preventDefault();
            // Closed: open. Open: into the first page of the group.
            if (!open) onToggle(true);
            else document.getElementById(id)?.querySelector<HTMLButtonElement>("button")?.focus();
          } else if (e.key === "ArrowLeft" && open) {
            e.preventDefault();
            onToggle(false);
          }
        }}
        className={cn(
          "relative mx-1 flex h-9 shrink-0 items-center gap-3.5 rounded-control px-3 text-start text-body transition-colors duration-150",
          "hover:bg-subtle-hover active:bg-subtle-pressed",
          inside && !expanded && "bg-subtle-hover",
        )}
      >
        {inside && !expanded && <Selection />}
        <AppIcon name={group.icon} size={20} />
        <span className="nav-label min-w-0 flex-1 truncate">{label}</span>
        <FluentIcon
          glyph={G.chevronDown}
          size={12}
          className={cn("nav-label text-fg-2 transition-transform duration-150", open && "rotate-180")}
        />
      </button>
      <div
        id={id}
        role="group"
        aria-label={label}
        className={cn("nav-fold grid transition-[grid-template-rows] duration-150", open ? "grid-rows-[1fr]" : "grid-rows-[0fr]")}
        inert={!open}
      >
        <div className="flex min-h-0 flex-col gap-1 overflow-hidden">
          {items.map((i) => (
            <NavBranch
              key={i.id}
              item={i}
              current={current}
              onSelect={onSelect}
              onLeft={() => header.current?.focus()}
            />
          ))}
        </div>
      </div>
      {fly && (
        <div
          ref={flyout}
          id={`${id}-flyout`}
          role="group"
          aria-label={label}
          className="fixed z-50 flex w-60 flex-col gap-0.5 rounded-overlay border border-card-stroke bg-dialog p-1 shadow-lg"
          style={{ top: fly.top, left: fly.left }}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              setFly(null);
              header.current?.focus();
            }
          }}
        >
          <div className="px-3 pt-1 pb-1 text-caption text-fg-2">{label}</div>
          {flat.map((i) => (
            <button
              key={i.id}
              type="button"
              aria-current={i.id === current ? "page" : undefined}
              onClick={() => {
                setFly(null);
                onSelect(i.id);
              }}
              className={cn(
                "relative flex h-9 items-center gap-3.5 rounded-control px-3 text-start text-body",
                i.parent && "ms-5",
                i.id === current ? "bg-subtle-hover" : "hover:bg-subtle-hover active:bg-subtle-pressed",
              )}
            >
              {i.id === current && <Selection />}
              <AppIcon name={i.icon} size={20} />
              <span className="min-w-0 flex-1 truncate">{t(titleKey(i.id))}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// -------------------------------------------------------------------- search

type Hit = { page: Page; section?: string; score: number };

const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();

/** The pages (title, description) and their sections that match every word
 *  of the query; titles first. */
function search(t: T, query: string, on: (p: Page) => boolean): Hit[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const all = (text: string) => words.every((w) => fold(text).includes(w));
  const hits: Hit[] = [];
  for (const p of PAGE_LIST) {
    if (!on(p.id)) continue;
    const title = t(titleKey(p.id));
    if (all(title)) hits.push({ page: p.id, score: fold(title).startsWith(words[0]) ? 0 : 1 });
    else if (all(t(descriptionKey(p.id)))) hits.push({ page: p.id, score: 3 });
    for (const s of t(keywordsKey(p.id)).split("|")) {
      if (s && all(s)) hits.push({ page: p.id, section: s, score: 2 });
    }
  }
  return hits.sort((a, b) => a.score - b.score).slice(0, 8);
}

function Search({ onOpen }: { onOpen: (p: Page, section?: string) => void }) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const on = usePagesOn();
  const hits = useMemo(() => search(t, query, on), [t, query, on]);

  // Ctrl+F or Ctrl+E puts the focus here, as in Windows Settings.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && !e.shiftKey && (e.key === "f" || e.key === "e" || e.key === "F" || e.key === "E")) {
        e.preventDefault();
        input.current?.focus();
        input.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const choose = (h: Hit | undefined) => {
    if (!h) return;
    onOpen(h.page, h.section);
    setQuery("");
    input.current?.blur();
  };
  const listId = "nav-search-results";
  return (
    <div className="nav-search relative mx-3 mb-2">
      <FluentIcon
        glyph={G.search}
        size={12}
        className="pointer-events-none absolute end-3 top-1/2 -translate-y-1/2 text-fg-2"
      />
      <input
        ref={input}
        type="search"
        role="combobox"
        aria-expanded={query.length > 0}
        aria-controls={listId}
        aria-activedescendant={hits.length ? `${listId}-${active}` : undefined}
        aria-label={t("common.nav.search")}
        placeholder={t("common.nav.search")}
        value={query}
        className="textbox w-full pe-8"
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setActive((a) => Math.min(a + 1, hits.length - 1));
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            setActive((a) => Math.max(a - 1, 0));
          } else if (e.key === "Enter") {
            e.preventDefault();
            choose(hits[active]);
          } else if (e.key === "Escape") {
            setQuery("");
          }
        }}
      />
      {query && (
        <ul
          id={listId}
          role="listbox"
          aria-label={t("common.nav.searchResults")}
          className="absolute inset-x-0 top-full z-40 mt-1 flex flex-col gap-0.5 rounded-overlay border border-card-stroke bg-dialog p-1 shadow-lg"
        >
          {hits.length === 0 && (
            <li className="px-3 py-2 text-caption text-fg-2">{t("common.nav.noResults", { query })}</li>
          )}
          {hits.map((h, i) => {
            const p = PAGE[h.page];
            return (
              <li
                key={`${h.page}-${h.section ?? ""}`}
                id={`${listId}-${i}`}
                role="option"
                aria-selected={i === active}
                onMouseDown={(e) => {
                  e.preventDefault();
                  choose(h);
                }}
                onMouseEnter={() => setActive(i)}
                className={cn(
                  "flex items-center gap-3 rounded-control px-3 py-1.5",
                  i === active && "bg-subtle-hover",
                )}
              >
                <AppIcon name={p.icon} size={16} />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-body">{h.section ?? t(titleKey(h.page))}</span>
                  {h.section && <span className="block truncate text-caption text-fg-2">{t(titleKey(h.page))}</span>}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

/** Left navigation pane (NavigationView): the search, the start pages, the
 *  groups that fold (accordion, as in PowerToys) and System at the bottom.
 *  The subpages are items below their page (revision 0.17.x). Collapses to
 *  icons on narrow windows. */
export function NavPane({
  page,
  onSelect,
  onOpen,
  doctorErrors,
}: {
  page: Page;
  onSelect: (p: Page) => void;
  onOpen: (p: Page, section?: string) => void;
  doctorErrors: number;
}) {
  const t = useT();
  const root = useRoot();
  const narrow = useNarrow();
  // The page marked in the pane: the page itself, or, for a hidden one
  // (Novo projeto), the page above it.
  const current = PAGE[page].hidden ? navPageOf(page) : page;
  // Phase 25: the pages of the areas that are off are not listed.
  const features = useFeatures();
  const of = (g: Group) => PAGE_LIST.filter((p) => !p.parent && p.group === g && features.pageOn(p.id));
  // Only the group of the current page is open at first; going to a page
  // of a folded group opens it. Kept while the window is open.
  const [open, setOpen] = useState<Set<Group>>(() => new Set([PAGE[current].group]));
  useEffect(() => {
    const g = PAGE[current].group;
    setOpen((o) => (o.has(g) ? o : new Set(o).add(g)));
  }, [current]);  const toggle = (g: Group, value: boolean) =>
    setOpen((o) => {
      const next = new Set(o);
      if (value) next.add(g);
      else next.delete(g);
      return next;
    });
  return (
    <PagesOn.Provider value={features.pageOn}>
      <nav className="nav scroll flex w-[280px] shrink-0 flex-col py-2" aria-label={t("common.nav.label")}>
      <div className="flex items-center gap-3 px-4 pt-3 pb-3">
        <img src="/mark.svg" alt="" className="size-6 shrink-0" />
        <div className="nav-label min-w-0">
          <div className="text-body-strong">Workbench</div>
          {/* A long root (up to 80 characters, no spaces) would widen the pane. */}
          <div className="text-caption text-fg-2 truncate" title={root}>
            {t("common.nav.subtitle", { root })}
          </div>
        </div>
      </div>
      <Search onOpen={onOpen} />
      <div className="flex flex-col gap-1">
        <NavGroup items={of("top")} current={current} onSelect={onSelect} doctorErrors={doctorErrors} />
        {FOLDING.filter((g) => of(g.id).length > 0).map((g) => (
          <FoldingGroup
            key={g.id}
            group={g}
            items={of(g.id)}
            current={current}
            open={open.has(g.id)}
            narrow={narrow}
            onToggle={(v) => toggle(g.id, v)}
            onSelect={onSelect}
          />
        ))}
      </div>
      <div className="min-h-4 flex-1" />
      <div className="mx-4 mb-1 h-px bg-divider" />
      <NavGroup
        title={t(SYSTEM.title)}
        items={of(SYSTEM.id)}
        current={current}
        onSelect={onSelect}
        doctorErrors={doctorErrors}
        first
      />
      </nav>
    </PagesOn.Provider>
  );
}
