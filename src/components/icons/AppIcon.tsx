// The colored icons of the pages and the groups of the navigation pane
// (phase 17): our own drawings, in the manner of the Windows Settings and
// PowerToys icons, with no shape copied from them. The small action icons
// stay on Segoe Fluent Icons (FluentIcon), as in Windows itself.
//
// Rules of every drawing (keep them when adding one):
// - a 20x20 grid with 1 unit of margin; one drawing, shown at 16, 20 and 24 px;
// - at most 3 main shapes and 1 detail; no stroke and no gap under 1.5 units,
//   no text, nothing that vanishes at 16 px;
// - a filled base with a soft vertical gradient, an edge of 1 unit one shade
//   darker (so it stands out on light and on dark) and a short shadow made of
//   the same shape moved down 1 unit (no filter: it stays sharp);
// - 2 to 3 colors per icon, from the palette below;
// - the base shapes go in a `b` group and the detail in a `d` group: in high
//   contrast the base turns CanvasText and the detail Canvas (index.css).
//
// The gradients are defined once for the page (<IconDefs />, mounted by the
// App), so an icon shown many times does not repeat them.

import type { ReactNode } from "react";

/** [top, bottom, edge]. */
type Tone = readonly [string, string, string];

const TONES = {
  blue: ["#5AAEFF", "#2672E6", "#1A56B5"],
  sky: ["#5CCBFF", "#1B95D8", "#11709F"],
  teal: ["#4FD2CC", "#139A96", "#0C716E"],
  tealLight: ["#9BEBE6", "#5AD3CD", "#0C716E"],
  indigo: ["#8494FF", "#3E52D6", "#2C3BA8"],
  green: ["#6DD679", "#2F9E44", "#217532"],
  yellow: ["#FFDB70", "#F5B731", "#C58A14"],
  amber: ["#F5C24A", "#DE9A1B", "#B07610"],
  orange: ["#FFAE5E", "#EE7A22", "#BD5A12"],
  orangeLight: ["#FFCB94", "#FFB066", "#BD5A12"],
  orangeDark: ["#E8812F", "#C95E14", "#9E470C"],
  violet: ["#A898FF", "#6E5CEB", "#4E3EC7"],
  violetLight: ["#CFC6FF", "#AE9FFF", "#4E3EC7"],
  violetDark: ["#7563EE", "#5442CF", "#3B2DA6"],
  lavender: ["#F4F1FF", "#DDD6FF", "#6E5CEB"],
  paper: ["#FFFFFF", "#E7EAF0", "#8F99A8"],
  red: ["#FF8595", "#E5384F", "#B52238"],
  gray: ["#C3C8CF", "#8A929D", "#626A75"],
  slate: ["#8FA3BB", "#55708F", "#3D536D"],
  wood: ["#DDA56E", "#A8703A", "#7D5226"],
} as const satisfies Record<string, Tone>;

type ToneName = keyof typeof TONES;

const SHADOW = "rgba(0, 0, 0, 0.16)";
const WHITE = "#FFFFFF";

type Kit = { fill: (t: ToneName) => string };

const gradient = (t: ToneName) => `wb-icon-${t}`;
const KIT: Kit = { fill: (t) => `url(#${gradient(t)})` };

/** A base shape: the shadow, then the shape with its gradient and its edge.
 *  The children carry only the geometry. */
function Solid({ k, tone, shadow = true, children }: { k: Kit; tone: ToneName; shadow?: boolean; children: ReactNode }) {
  return (
    <>
      {shadow && (
        <g className="s" transform="translate(0 1)" fill={SHADOW}>
          {children}
        </g>
      )}
      <g className="b" fill={k.fill(tone)} stroke={TONES[tone][2]} strokeOpacity={0.75} strokeWidth={1} strokeLinejoin="round">
        {children}
      </g>
    </>
  );
}

/** The detail: lines (`stroke`) or small shapes (`fill`). */
function Detail({ stroke, fill, width = 1.5, children }: { stroke?: string; fill?: string; width?: number; children: ReactNode }) {
  return (
    <g
      className="d"
      fill={fill ?? "none"}
      stroke={stroke ?? "none"}
      strokeWidth={width}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </g>
  );
}

/** A box given by its outer bounds (the edge is drawn inside them). */
const Box = ({ x, y, w, h, r }: { x: number; y: number; w: number; h: number; r: number }) => (
  <rect x={x + 0.5} y={y + 0.5} width={w - 1} height={h - 1} rx={r} />
);

/** A cylinder: the body and the lighter top. */
function Cylinder({ k, cx, top, rx, ry, h, tone, topTone }: { k: Kit; cx: number; top: number; rx: number; ry: number; h: number; tone: ToneName; topTone: ToneName }) {
  const body = `M${cx - rx} ${top}v${h}a${rx} ${ry} 0 0 0 ${2 * rx} 0v${-h}Z`;
  return (
    <>
      <Solid k={k} tone={tone}>
        <path d={body} />
      </Solid>
      <Solid k={k} tone={topTone} shadow={false}>
        <ellipse cx={cx} cy={top} rx={rx} ry={ry} />
      </Solid>
    </>
  );
}

/** A cube seen from above: the top, the left and the right faces. */
function Cube({ k, top, left, right }: { k: Kit; top: ToneName; left: ToneName; right: ToneName }) {
  return (
    <>
      <g className="s" transform="translate(0 1)" fill={SHADOW}>
        <path d="M10 2.5 17.5 6v8L10 17.5 2.5 14V6Z" />
      </g>
      <Solid k={k} tone={left} shadow={false}>
        <path d="M2.5 6 10 9.5v8L2.5 14Z" />
      </Solid>
      <Solid k={k} tone={right} shadow={false}>
        <path d="M17.5 6 10 9.5v8l7.5-3.5Z" />
      </Solid>
      <Solid k={k} tone={top} shadow={false}>
        <path d="M10 2.5 17.5 6 10 9.5 2.5 6Z" />
      </Solid>
    </>
  );
}

/** A gear with `n` teeth and a hole in the middle (even-odd). */
function gear(cx: number, cy: number, ro: number, ri: number, n: number, hole: number) {
  const step = (2 * Math.PI) / n;
  const p = (r: number, a: number) => `${(cx + r * Math.cos(a)).toFixed(2)} ${(cy + r * Math.sin(a)).toFixed(2)}`;
  let d = "";
  for (let i = 0; i < n; i++) {
    const c = i * step - Math.PI / 2;
    d += `${i === 0 ? "M" : "L"}${p(ri, c - step * 0.26)}L${p(ro, c - step * 0.15)}L${p(ro, c + step * 0.15)}L${p(ri, c + step * 0.26)}`;
    d += `A${ri} ${ri} 0 0 1 ${p(ri, c + step * 0.74)}`;
  }
  d += `ZM${cx + hole} ${cy}A${hole} ${hole} 0 1 0 ${cx - hole} ${cy}A${hole} ${hole} 0 1 0 ${cx + hole} ${cy}Z`;
  return d;
}

const GEAR = gear(10, 10, 8.5, 6.4, 8, 2.8);

/** The folder of Projects (and of New project). */
const Folder = ({ k }: { k: Kit }) => (
  <>
    <Solid k={k} tone="amber">
      <path d="M2.5 15.5V5a1.5 1.5 0 0 1 1.5-1.5h3.6l1.8 1.8H16a1.5 1.5 0 0 1 1.5 1.5v8.7Z" />
    </Solid>
    <Solid k={k} tone="yellow" shadow={false}>
      <Box x={2} y={7.5} w={16} h={10} r={1.5} />
    </Solid>
  </>
);

const DRAW = {
  dashboard: (k: Kit) => (
    <>
      <Solid k={k} tone="blue">
        <Box x={2} y={2} w={7.25} h={8.5} r={1.5} />
      </Solid>
      <Solid k={k} tone="teal">
        <Box x={10.75} y={2} w={7.25} h={5} r={1.5} />
      </Solid>
      <Solid k={k} tone="violet">
        <Box x={2} y={12} w={7.25} h={6} r={1.5} />
      </Solid>
      <Solid k={k} tone="blue">
        <Box x={10.75} y={8.5} w={7.25} h={9.5} r={1.5} />
      </Solid>
    </>
  ),
  projects: (k: Kit) => <Folder k={k} />,
  "new-project": (k: Kit) => (
    <>
      <Folder k={k} />
      <Solid k={k} tone="green">
        <circle cx={14.5} cy={14.5} r={4} />
      </Solid>
      <Detail stroke={WHITE}>
        <path d="M14.5 12.5v4M12.5 14.5h4" />
      </Detail>
    </>
  ),
  languages: (k: Kit) => (
    <>
      <Solid k={k} tone="indigo">
        <Box x={2} y={3} w={16} h={14} r={3} />
      </Solid>
      <Detail stroke={WHITE}>
        <path d="M8.2 6.5c-1.2 0-1.7.6-1.7 1.6v.6c0 .8-.4 1.2-1.2 1.3.8.1 1.2.5 1.2 1.3v.6c0 1 .5 1.6 1.7 1.6M11.8 6.5c1.2 0 1.7.6 1.7 1.6v.6c0 .8.4 1.2 1.2 1.3-.8.1-1.2.5-1.2 1.3v.6c0 1-.5 1.6-1.7 1.6" />
      </Detail>
    </>
  ),
  php: (k: Kit) => (
    <>
      <Solid k={k} tone="lavender">
        <path d="M4.5 2.5h7.5l3.5 3.5v11.5h-11Z" />
      </Solid>
      <Detail stroke={TONES.violet[2]} width={1.6}>
        <path d="M8.6 9 6.6 11.25l2 2.25M11.4 9l2 2.25-2 2.25" />
      </Detail>
    </>
  ),
  extensions: (k: Kit) => (
    <Solid k={k} tone="violet">
      <path d="M3.5 6.5a1 1 0 0 1 1-1H7a2.2 2.2 0 1 1 4 0h2.5a1 1 0 0 1 1 1V9a2.2 2.2 0 1 1 0 4v3.5a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1Z" />
    </Solid>
  ),
  profile: (k: Kit) => (
    <>
      <Solid k={k} tone="paper">
        <Box x={2} y={3.5} w={16} h={13} r={2} />
      </Solid>
      <Detail stroke={TONES.gray[2]}>
        <path d="M5 8h10M5 12.5h10" />
      </Detail>
      <Solid k={k} tone="violet" shadow={false}>
        <circle cx={8} cy={8} r={2} />
        <circle cx={12.5} cy={12.5} r={2} />
      </Solid>
    </>
  ),
  node: (k: Kit) => (
    <>
      <Solid k={k} tone="green">
        <Box x={2} y={3} w={16} h={14} r={2.5} />
      </Solid>
      <Detail stroke={WHITE} width={1.7}>
        <path d="m6 7.5 3 2.5-3 2.5M10.5 13h3.5" />
      </Detail>
    </>
  ),
  pnpm: (k: Kit) => <Cube k={k} top="orangeLight" left="orange" right="orangeDark" />,
  python: (k: Kit) => (
    <>
      <Solid k={k} tone="blue">
        <Box x={3.5} y={2} w={13} h={16} r={1.5} />
      </Solid>
      <Solid k={k} tone="yellow" shadow={false}>
        <path d="M11.5 2.5v6.5l1.75-1.4L15 9V2.5Z" />
      </Solid>
      <Detail stroke={WHITE}>
        <path d="M6.5 12h5M6.5 15h3.5" />
      </Detail>
    </>
  ),
  uv: (k: Kit) => (
    <>
      <Cube k={k} top="violetLight" left="violet" right="violetDark" />
      <Solid k={k} tone="yellow" shadow={false}>
        <path d="M14 8.5 10.5 13.5H13l-1 5 4.5-6.5h-2.6l1.3-3.5Z" />
      </Solid>
    </>
  ),
  // Phase 20: a block of braces, with no cup nor logo.
  java: (k: Kit) => (
    <>
      <Solid k={k} tone="red">
        <Box x={2} y={3} w={16} h={14} r={2.5} />
      </Solid>
      <Detail stroke={WHITE} width={1.5}>
        <path d="M8 6.5c-1.4 0-1.5.7-1.5 1.8S6.3 10 5.3 10c1 0 1.2.6 1.2 1.7s.1 1.8 1.5 1.8M12 6.5c1.4 0 1.5.7 1.5 1.8s.2 1.7 1.2 1.7c-1 0-1.2.6-1.2 1.7s-.1 1.8-1.5 1.8" />
      </Detail>
    </>
  ),
  // Phase 19: a ball of yarn, a bun and a play button on a disc: our own drawings.
  yarn: (k: Kit) => (
    <>
      <Solid k={k} tone="sky">
        <circle cx={10} cy={10} r={7.5} />
      </Solid>
      <Detail stroke={WHITE} width={1.5}>
        <path d="M4.8 8c3.4 2.2 7 2.2 10.4 0M5.4 12.2c3.1 1.9 6.1 1.9 9.2 0" />
      </Detail>
    </>
  ),
  bun: (k: Kit) => (
    <>
      <Solid k={k} tone="amber">
        <path d="M2.5 11.5C2.5 7 6 4 10 4s7.5 3 7.5 7.5c0 3-3.4 5-7.5 5s-7.5-2-7.5-5Z" />
      </Solid>
      <Detail fill={TONES.wood[2]}>
        <circle cx={7.2} cy={11} r={1.1} />
        <circle cx={12.8} cy={11} r={1.1} />
      </Detail>
    </>
  ),
  deno: (k: Kit) => (
    <>
      <Solid k={k} tone="teal">
        <circle cx={10} cy={10} r={7.5} />
      </Solid>
      <Detail fill={WHITE}>
        <path d="M8 6.5v7l5.5-3.5Z" />
      </Detail>
    </>
  ),
  composer: (k: Kit) => (
    <>
      <Solid k={k} tone="amber">
        <Box x={2} y={3} w={16} h={14} r={2.5} />
      </Solid>
      <Detail stroke={WHITE} width={1.6}>
        <path d="M8.5 13V7.5l5-1.3v5.3" />
      </Detail>
      <Detail fill={WHITE}>
        <circle cx={7} cy={13.2} r={1.5} />
        <circle cx={12} cy={11.7} r={1.5} />
      </Detail>
    </>
  ),
  git: (k: Kit) => (
    <>
      <Solid k={k} tone="orange">
        <rect x={4} y={4} width={12} height={12} rx={2.5} transform="rotate(45 10 10)" />
      </Solid>
      <Detail stroke={WHITE} width={1.5}>
        <path d="M8.5 6.8V13.2M8.5 12c0-1.6 1.1-2.1 4-2.1" />
      </Detail>
      <Detail fill={WHITE}>
        <circle cx={8.5} cy={6.6} r={1.4} />
        <circle cx={8.5} cy={13.4} r={1.4} />
        <circle cx={12.6} cy={9.9} r={1.4} />
      </Detail>
    </>
  ),
  clis: (k: Kit) => (
    <>
      <Solid k={k} tone="slate">
        <Box x={2} y={3} w={16} h={14} r={2.5} />
      </Solid>
      <Detail stroke={WHITE} width={1.6}>
        <path d="M6 7.5 8.8 10 6 12.5M10.5 13h3.5" />
      </Detail>
    </>
  ),
  "services-group": (k: Kit) => (
    <>
      <Solid k={k} tone="slate">
        <Box x={3} y={2.5} w={14} h={6.5} r={1.5} />
        <Box x={3} y={11} w={14} h={6.5} r={1.5} />
      </Solid>
      <Detail fill="#4BE06A">
        <circle cx={6.5} cy={5.75} r={1.25} />
        <circle cx={6.5} cy={14.25} r={1.25} />
      </Detail>
    </>
  ),
  databases: (k: Kit) => (
    <>
      <Cylinder k={k} cx={13} top={4} rx={5} ry={2} h={8.5} tone="teal" topTone="tealLight" />
      <Cylinder k={k} cx={8} top={8.5} rx={5.5} ry={2.2} h={7.5} tone="blue" topTone="sky" />
    </>
  ),
  mysql: (k: Kit) => (
    <>
      <Cylinder k={k} cx={10} top={4.5} rx={6.5} ry={2.5} h={10} tone="teal" topTone="tealLight" />
      <Detail stroke={WHITE} width={1.5}>
        <path d="M3.5 10a6.5 2.5 0 0 0 13 0" opacity={0.75} />
      </Detail>
    </>
  ),
  postgresql: (k: Kit) => (
    <>
      <Cylinder k={k} cx={10} top={4.5} rx={6.5} ry={2.5} h={10} tone="indigo" topTone="blue" />
      <Detail stroke={WHITE} width={1.5}>
        <path d="M3.5 10a6.5 2.5 0 0 0 13 0" opacity={0.75} />
      </Detail>
    </>
  ),
  sqlite: (k: Kit) => (
    <>
      <Solid k={k} tone="sky">
        <Box x={3} y={2} w={11} h={15} r={1.75} />
      </Solid>
      <Cylinder k={k} cx={13} top={9} rx={4.5} ry={1.8} h={7} tone="indigo" topTone="blue" />
      <Detail stroke={WHITE} width={1.5}>
        <path d="M6 6h5" />
      </Detail>
    </>
  ),
  mail: (k: Kit) => (
    <>
      <Solid k={k} tone="orange">
        <Box x={2} y={4.5} w={16} h={11.5} r={1.75} />
      </Solid>
      <Detail stroke={WHITE}>
        <path d="m4.5 7.5 5.5 4 5.5-4" />
      </Detail>
    </>
  ),
  web: (k: Kit) => (
    <>
      <Solid k={k} tone="sky">
        <circle cx={10} cy={10} r={7.75} />
      </Solid>
      <Detail stroke={WHITE}>
        <ellipse cx={10} cy={10} rx={3.25} ry={7} opacity={0.85} />
        <path d="M3.6 7h12.8M3.6 13h12.8" opacity={0.85} />
      </Detail>
    </>
  ),
  sites: (k: Kit) => (
    <>
      <Solid k={k} tone="paper">
        <Box x={2} y={3} w={16} h={14} r={2} />
      </Solid>
      <Solid k={k} tone="sky" shadow={false}>
        <path d="M2.5 7.5v-2a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v2Z" />
      </Solid>
      <Detail stroke={TONES.paper[2]}>
        <path d="M5.5 11h9M5.5 14h5.5" />
      </Detail>
    </>
  ),
  domains: (k: Kit) => (
    <>
      <Solid k={k} tone="teal">
        <path d="M10 2 17 4.5v5c0 4.2-3 7-7 8.5-4-1.5-7-4.3-7-8.5v-5Z" />
      </Solid>
      <Detail stroke={TONES.amber[2]} width={1.5}>
        <path d="M8.25 9.5V8.25a1.75 1.75 0 0 1 3.5 0V9.5" />
      </Detail>
      <Solid k={k} tone="yellow" shadow={false}>
        <Box x={6.5} y={9} w={7} h={5.5} r={1} />
      </Solid>
    </>
  ),
  nginx: (k: Kit) => (
    <>
      <Solid k={k} tone="slate">
        <Box x={5} y={2.5} w={10} h={15} r={1.5} />
      </Solid>
      <Solid k={k} tone="green">
        <path d="M1.5 8.5h11.5V5.5l5.5 4.5-5.5 4.5v-3H1.5Z" />
      </Solid>
    </>
  ),
  doctor: (k: Kit) => (
    <>
      <Solid k={k} tone="red">
        <path d="M10 17.5C4.5 13.8 2 10.8 2 7.6 2 5 4 3 6.4 3c1.6 0 2.8.9 3.6 2.1C10.8 3.9 12 3 13.6 3 16 3 18 5 18 7.6c0 3.2-2.5 6.2-8 9.9Z" />
      </Solid>
      <Detail stroke={WHITE}>
        <path d="M4.5 9.5h2.5l1.5-2.5 2 5 1.5-2.5h3.5" />
      </Detail>
    </>
  ),
  cleanup: (k: Kit) => (
    <g transform="rotate(35 10 10)">
      <Solid k={k} tone="wood">
        <Box x={9} y={0.5} w={2} h={9} r={1} />
      </Solid>
      <Solid k={k} tone="yellow">
        <path d="M7 10.5h6l2 7.5H5Z" />
      </Solid>
      <Detail stroke={TONES.amber[2]} width={1.5}>
        <path d="M8.6 13v3.5M11.4 13v3.5" opacity={0.7} />
      </Detail>
      <Solid k={k} tone="orange" shadow={false}>
        <Box x={6.5} y={8.5} w={7} h={2.5} r={0.75} />
      </Solid>
    </g>
  ),
  downloads: (k: Kit) => (
    <>
      <Solid k={k} tone="slate">
        <path d="M2.5 11.5h4l1.5 2h4l1.5-2h4v5a1.5 1.5 0 0 1-1.5 1.5H4a1.5 1.5 0 0 1-1.5-1.5Z" />
      </Solid>
      <Solid k={k} tone="blue">
        <path d="M8 2.5h4V8h3l-5 5-5-5h3Z" />
      </Solid>
    </>
  ),
  settings: (k: Kit) => (
    <Solid k={k} tone="gray">
      <path d={GEAR} fillRule="evenodd" />
    </Solid>
  ),
} satisfies Record<string, (k: Kit) => ReactNode>;

export type IconName = keyof typeof DRAW;
export const ICON_NAMES = Object.keys(DRAW) as IconName[];

/** The gradients of every icon: once per page, before the icons. */
export function IconDefs() {
  return (
    <svg width="0" height="0" aria-hidden focusable="false" style={{ position: "absolute" }}>
      <defs>
        {(Object.keys(TONES) as ToneName[]).map((t) => (
          <linearGradient key={t} id={gradient(t)} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor={TONES[t][0]} />
            <stop offset="1" stopColor={TONES[t][1]} />
          </linearGradient>
        ))}
      </defs>
    </svg>
  );
}

/** One of the colored icons; decorative (the label is the text beside it). */
export function AppIcon({ name, size = 16, className }: { name: IconName; size?: number; className?: string }) {
  return (
    <svg
      viewBox="0 0 20 20"
      width={size}
      height={size}
      aria-hidden
      focusable="false"
      className={className ? `app-icon shrink-0 ${className}` : "app-icon shrink-0"}
    >
      {DRAW[name](KIT)}
    </svg>
  );
}
