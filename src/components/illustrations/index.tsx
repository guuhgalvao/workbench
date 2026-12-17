// The illustrations of the page headers (phase 17): our own drawings, plain
// geometry in the line of public/mark.svg, one per area. They take the
// color of the area (`currentColor`) and the surfaces of the theme, so they
// follow light, dark and high contrast without separate files.

import type { ReactNode } from "react";

import type { Page } from "../../lib/pages";

/** A soft panel with a tinted gradient: the base of every drawing. */
function Frame({ children }: { children: ReactNode }) {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden className="illustration">
      <defs>
        <linearGradient id="ill-bg" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="currentColor" stopOpacity="0.20" />
          <stop offset="1" stopColor="currentColor" stopOpacity="0.04" />
        </linearGradient>
      </defs>
      <rect x="1" y="1" width="158" height="98" rx="10" fill="url(#ill-bg)" stroke="currentColor" strokeOpacity="0.25" />
      {children}
    </svg>
  );
}

/** A small window: title bar and body, at (x, y). */
function Window({ x, y, w, h }: { x: number; y: number; w: number; h: number }) {
  return (
    <g>
      <rect x={x} y={y} width={w} height={h} rx="5" fill="var(--card)" stroke="currentColor" strokeOpacity="0.5" />
      <path d={`M${x} ${y + 10}h${w}`} stroke="currentColor" strokeOpacity="0.35" />
      <circle cx={x + 6} cy={y + 5} r="1.6" fill="currentColor" />
      <circle cx={x + 11} cy={y + 5} r="1.6" fill="currentColor" fillOpacity="0.5" />
    </g>
  );
}

const line = (x: number, y: number, w: number, o = 0.45) => (
  <rect x={x} y={y} width={w} height="3" rx="1.5" fill="currentColor" fillOpacity={o} />
);

const ART: Partial<Record<Page, ReactNode>> = {
  projects: (
    <Frame>
      <path d="M30 34h26l6 6h38a4 4 0 0 1 4 4v32a4 4 0 0 1-4 4H30a4 4 0 0 1-4-4V38a4 4 0 0 1 4-4z" fill="currentColor" fillOpacity="0.35" />
      <path d="M44 46h38a4 4 0 0 1 4 4v26a4 4 0 0 1-4 4H40a4 4 0 0 1-4-4V50a4 4 0 0 1 4-4z" fill="var(--card)" stroke="currentColor" strokeOpacity="0.6" />
      <circle cx="122" cy="34" r="12" fill="currentColor" />
      <path d="M122 28v12M116 34h12" stroke="var(--card)" strokeWidth="2.5" strokeLinecap="round" />
    </Frame>
  ),
  php: (
    <Frame>
      <Window x={22} y={22} w={84} h={58} />
      <path d="M40 46l-8 8 8 8M64 46l8 8-8 8M57 42l-10 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
      <ellipse cx="124" cy="52" rx="20" ry="12" fill="currentColor" fillOpacity="0.85" />
      <path d="M114 48v8M120 48v8M114 52h6M128 48v8M128 48h3a2 2 0 0 1 0 4h-3" stroke="var(--card)" strokeWidth="1.6" strokeLinecap="round" fill="none" />
    </Frame>
  ),
  node: (
    <Frame>
      <path d="M80 18l26 15v30L80 78 54 63V33z" fill="currentColor" fillOpacity="0.85" />
      <path d="M80 30l16 9v18l-16 9-16-9V39z" fill="var(--card)" fillOpacity="0.9" />
      <path d="M74 52c0 3 2 4 6 4s6-1 6-4-3-3-6-4-6-1-6-4 2-4 6-4 6 1 6 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      {line(118, 40, 24)}
      {line(118, 48, 16, 0.3)}
      {line(18, 48, 22, 0.3)}
      {line(18, 56, 16)}
    </Frame>
  ),
  python: (
    <Frame>
      <path d="M68 24h18a8 8 0 0 1 8 8v14H66a8 8 0 0 0-8 8v8h-4a8 8 0 0 1-8-8V44a8 8 0 0 1 8-8h14z" fill="currentColor" fillOpacity="0.85" />
      <path d="M92 76H74a8 8 0 0 1-8-8V54h28a8 8 0 0 0 8-8v-8h4a8 8 0 0 1 8 8v12a8 8 0 0 1-8 8H92z" fill="currentColor" fillOpacity="0.45" />
      <circle cx="73" cy="31" r="2.5" fill="var(--card)" />
      <circle cx="87" cy="69" r="2.5" fill="var(--card)" />
    </Frame>
  ),
  java: (
    <Frame>
      <Window x={22} y={22} w={78} h={58} />
      <path d="M52 40c-6 0-6 3-6 7s-1 7-5 7c4 0 5 3 5 7s0 7 6 7M70 40c6 0 6 3 6 7s1 7 5 7c-4 0-5 3-5 7s0 7-6 7" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
      <rect x="112" y="52" width="16" height="16" rx="3" fill="currentColor" fillOpacity="0.85" />
      <rect x="131" y="52" width="16" height="16" rx="3" fill="currentColor" fillOpacity="0.45" />
      <rect x="121" y="33" width="16" height="16" rx="3" fill="currentColor" fillOpacity="0.65" />
    </Frame>
  ),
  databases: (
    <Frame>
      {[0, 1, 2].map((i) => (
        <g key={i}>
          <path d={`M54 ${30 + i * 16}v12c0 5 12 8 26 8s26-3 26-8V${30 + i * 16}`} fill="currentColor" fillOpacity={0.75 - i * 0.2} />
          <ellipse cx="80" cy={30 + i * 16} rx="26" ry="7" fill="var(--card)" stroke="currentColor" strokeOpacity="0.7" />
        </g>
      ))}
    </Frame>
  ),
  mail: (
    <Frame>
      <rect x="40" y="28" width="80" height="50" rx="6" fill="var(--card)" stroke="currentColor" strokeOpacity="0.7" />
      <path d="M42 32l38 26 38-26" fill="none" stroke="currentColor" strokeWidth="3" strokeLinejoin="round" />
      <circle cx="118" cy="30" r="9" fill="currentColor" />
    </Frame>
  ),
  sites: (
    <Frame>
      <circle cx="62" cy="50" r="26" fill="currentColor" fillOpacity="0.2" stroke="currentColor" strokeWidth="2.5" />
      <ellipse cx="62" cy="50" rx="11" ry="26" fill="none" stroke="currentColor" strokeWidth="2" />
      <path d="M36 50h52M40 37h44M40 63h44" stroke="currentColor" strokeWidth="2" />
      <Window x={96} y={30} w={46} h={40} />
      {line(102, 48, 30)}
      {line(102, 56, 22, 0.3)}
    </Frame>
  ),
  doctor: (
    <Frame>
      <path d="M80 78s-30-16-30-36a15 15 0 0 1 30-6 15 15 0 0 1 30 6c0 20-30 36-30 36z" fill="currentColor" fillOpacity="0.3" stroke="currentColor" strokeWidth="2" />
      <path d="M54 52h14l5-10 8 20 6-12h19" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
    </Frame>
  ),
  cleanup: (
    <Frame>
      <rect x="40" y="56" width="16" height="22" rx="3" fill="currentColor" fillOpacity="0.3" />
      <rect x="60" y="44" width="16" height="34" rx="3" fill="currentColor" fillOpacity="0.5" />
      <rect x="80" y="64" width="16" height="14" rx="3" fill="currentColor" fillOpacity="0.85" />
      <path d="M118 22l-14 34" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
      <path d="M98 54l14 6-4 18-18-8z" fill="currentColor" />
    </Frame>
  ),
  settings: (
    <Frame>
      {[34, 50, 66].map((y, i) => (
        <g key={y}>
          <rect x="36" y={y - 1.5} width="88" height="3" rx="1.5" fill="currentColor" fillOpacity="0.35" />
          <circle cx={[60, 104, 78][i]} cy={y} r="7" fill="var(--card)" stroke="currentColor" strokeWidth="3" />
        </g>
      ))}
    </Frame>
  ),
};

/** The illustration of a page's header, if it has one (the first page of
 *  each area). */
export function Illustration({ page }: { page: Page }) {
  return ART[page] ?? null;
}

export const hasIllustration = (page: Page) => page in ART;
